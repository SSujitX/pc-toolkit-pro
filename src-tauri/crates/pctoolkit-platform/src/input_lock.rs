//! Temporary keyboard / mouse lock built on low-level Windows input hooks.
//!
//! One dedicated thread owns everything: the optional global lock hotkey (`RegisterHotKey`), a
//! `WH_KEYBOARD_LL` hook plus a `WH_MOUSE_LL` hook while locked, and, while unlocked, a listening
//! `WH_KEYBOARD_LL` hook only when the user chose to lock by typing the word. That one never
//! swallows a key and remembers no key, only how far the word has matched. Low-level hooks are
//! called on the installing thread through its message loop, so that thread does nothing else;
//! Windows silently drops a hook whose callback answers too slowly.
//!
//! Limits that callers must report honestly:
//! - the secure desktop (Ctrl+Alt+Del, UAC prompts, the sign-in screen) never reaches a hook;
//! - a non-elevated process receives no input aimed at an elevated window (UIPI);
//! - hooks end with the process, so this is a convenience lock, not a security boundary;
//! - pointer events tagged with `pointer_input::OWN_INPUT_TAG` (the app's own Mouse Jiggler) are
//!   let through, and any program can set that tag.
//!
//! The decision logic ([`KeyTracker`], [`WordWatcher`], [`MouseTracker`]) is pure so it can be unit tested.

use crate::{PlatformError, PlatformResult};

/// Virtual-key codes used by the trackers (stable Win32 values).
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_LSHIFT: u32 = 0xA0;
const VK_RSHIFT: u32 = 0xA1;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;

/// After this long without any keyboard event nothing can still be held (a held key auto-repeats),
/// so remembered modifier state is dropped. This heals key releases the hook never saw, for
/// example while the secure desktop was showing.
const KEY_IDLE_RESET_MS: u32 = 1500;

/// Longest unlock word, in key presses.
pub const UNLOCK_WORD_MAX_KEYS: usize = 32;
/// A pause this long while typing the unlock word starts it over.
const WORD_IDLE_RESET_MS: u32 = 5000;
/// How often the hooks are put back at the front of the hook chain while locked.
#[cfg(windows)]
const HOOK_REFRESH_MS: u32 = 1000;
/// How often the listening hook is renewed while unlocked. It only heals a hook that Windows
/// dropped, so it can be rare.
#[cfg(windows)]
const WATCH_REFRESH_MS: u32 = 60_000;

/// What one lock held back. Counts only: which keys were pressed is never kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LockStats {
    /// Swallowed key presses; auto-repeat and the keys that unlocked are not counted.
    pub blocked_keys: u32,
    pub blocked_clicks: u32,
    /// Swallowed wheel steps, vertical and horizontal.
    pub blocked_scrolls: u32,
}

/// Reported to the owner after every lock and unlock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockChange {
    Locked,
    Unlocked(LockStats),
}

/// A word typed key by key (letters and digits) that unlocks, as an alternative to the shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnlockWord {
    keys: [u8; UNLOCK_WORD_MAX_KEYS],
    len: u8,
}

impl UnlockWord {
    /// `keys` are the virtual-key codes of `0`–`9` / `A`–`Z` in typing order. `None` when the
    /// word is empty, too long, or contains another key.
    pub fn new(keys: &[u32]) -> Option<Self> {
        if keys.is_empty() || keys.len() > UNLOCK_WORD_MAX_KEYS || !keys.iter().all(|vk| is_word_key(*vk)) {
            return None;
        }
        let mut stored = [0u8; UNLOCK_WORD_MAX_KEYS];
        for (slot, vk) in stored.iter_mut().zip(keys) {
            *slot = *vk as u8;
        }
        Some(Self { keys: stored, len: keys.len() as u8 })
    }

    fn keys(&self) -> &[u8] {
        &self.keys[..usize::from(self.len)]
    }
}

/// Top-row digits and letters.
fn is_word_key(vk: u32) -> bool {
    matches!(vk, 0x30..=0x39 | 0x41..=0x5A)
}

/// The key a press contributes to the unlock word; numeric-keypad digits count as digits.
fn word_key(vk: u32) -> Option<u8> {
    match vk {
        0x60..=0x69 => Some((vk - 0x30) as u8),
        _ if is_word_key(vk) => Some(vk as u8),
        _ => None,
    }
}

/// Modifiers plus one main key. Pressing it locks (global hotkey) and unlocks (seen by the hook).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockShortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Virtual-key code of the non-modifier key.
    pub vk: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputLockConfig {
    pub shortcut: LockShortcut,
    /// Optional word that also unlocks when typed while locked.
    pub unlock_word: Option<UnlockWord>,
    /// Typing the word while unlocked locks. This needs a listening keyboard hook.
    pub lock_with_word: bool,
    /// Register the shortcut as a global hotkey that locks. Unlocking never depends on this.
    pub hotkey_enabled: bool,
    pub block_keyboard: bool,
    /// Buttons and wheel.
    pub block_mouse_buttons: bool,
    pub freeze_pointer: bool,
}

impl InputLockConfig {
    pub fn blocks_anything(&self) -> bool {
        self.block_keyboard || self.block_mouse_buttons || self.freeze_pointer
    }

    /// The word to listen for while unlocked.
    fn lock_word(&self) -> Option<UnlockWord> {
        self.unlock_word.filter(|_| self.lock_with_word)
    }
}

/// State of one way to lock from any program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerStatus {
    /// Not requested.
    Off,
    Ready,
    /// Another program already owns the shortcut, or Windows refused the listening hook.
    Unavailable,
}

/// What [`InputLock::configure`] could set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockTriggers {
    pub hotkey: TriggerStatus,
    pub word: TriggerStatus,
}

/// 256-bit set of virtual-key codes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct KeySet([u64; 4]);

impl KeySet {
    fn insert(&mut self, vk: u32) {
        if vk < 256 {
            self.0[(vk / 64) as usize] |= 1 << (vk % 64);
        }
    }
    fn contains(&self, vk: u32) -> bool {
        vk < 256 && self.0[(vk / 64) as usize] & (1 << (vk % 64)) != 0
    }
    /// Returns whether the key was present.
    fn remove(&mut self, vk: u32) -> bool {
        let present = self.contains(vk);
        if present {
            self.0[(vk / 64) as usize] &= !(1 << (vk % 64));
        }
        present
    }
}

/// One bit per physical modifier key, so releasing the left key does not clear the right one.
fn modifier_bit(vk: u32) -> Option<u8> {
    Some(match vk {
        VK_LCONTROL | VK_CONTROL => 1 << 0,
        VK_RCONTROL => 1 << 1,
        VK_LMENU | VK_MENU => 1 << 2,
        VK_RMENU => 1 << 3,
        VK_LSHIFT | VK_SHIFT => 1 << 4,
        VK_RSHIFT => 1 << 5,
        VK_LWIN => 1 << 6,
        VK_RWIN => 1 << 7,
        _ => return None,
    })
}

const CTRL_BITS: u8 = 0b0000_0011;
const ALT_BITS: u8 = 0b0000_1100;
const SHIFT_BITS: u8 = 0b0011_0000;
const WIN_BITS: u8 = 0b1100_0000;

const MODIFIER_KEYS: [u32; 8] = [
    VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN,
];

/// What the keyboard hook should do with one event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyVerdict {
    /// Swallow the event instead of passing it on.
    pub block: bool,
    /// The unlock shortcut was completed; remove the hooks.
    pub unlock: bool,
}

/// Keyboard policy while locked: which events to swallow and when the unlock shortcut was typed.
///
/// The shortcut counts when its main key goes down with exactly its modifiers held; the unlock
/// word counts when its last key goes down after the rest were typed in order (fresh presses
/// only, so a held key never types it). Unlocking happens when that final key is released, so no
/// auto-repeat of it reaches the foreground program afterwards. A key the system saw go down before the lock keeps its release (otherwise the
/// system would consider it stuck); a key whose press was swallowed has its release swallowed too.
#[derive(Debug, Clone)]
pub struct KeyTracker {
    shortcut: LockShortcut,
    block_keyboard: bool,
    held_before_lock: KeySet,
    swallowed: KeySet,
    modifiers: u8,
    /// Keys currently held, to tell a fresh press from auto-repeat.
    down: KeySet,
    /// The key whose release unlocks, once the shortcut or the word was completed.
    armed: Option<u32>,
    unlock_word: Option<UnlockWord>,
    /// The most recent word keys, at most as many as the word is long.
    typed: [u8; UNLOCK_WORD_MAX_KEYS],
    typed_len: usize,
    last_event_ms: Option<u32>,
    blocked_presses: u32,
}

impl KeyTracker {
    /// `is_down` reports the system key state at lock time (nothing has been swallowed yet).
    pub fn new(
        shortcut: LockShortcut,
        unlock_word: Option<UnlockWord>,
        block_keyboard: bool,
        is_down: impl Fn(u32) -> bool,
    ) -> Self {
        let mut held_before_lock = KeySet::default();
        // 1..=7 are mouse buttons and reserved codes, not keyboard keys.
        for vk in 8..256 {
            if is_down(vk) {
                held_before_lock.insert(vk);
            }
        }
        let mut modifiers = 0;
        for vk in MODIFIER_KEYS {
            if held_before_lock.contains(vk) {
                modifiers |= modifier_bit(vk).unwrap_or(0);
            }
        }
        Self {
            shortcut,
            block_keyboard,
            down: held_before_lock,
            held_before_lock,
            swallowed: KeySet::default(),
            modifiers,
            armed: None,
            unlock_word,
            typed: [0; UNLOCK_WORD_MAX_KEYS],
            typed_len: 0,
            last_event_ms: None,
            blocked_presses: 0,
        }
    }

    /// Key presses swallowed so far (see `LockStats::blocked_keys`).
    pub fn blocked_presses(&self) -> u32 {
        self.blocked_presses
    }

    fn shortcut_modifiers_held(&self) -> bool {
        (self.modifiers & CTRL_BITS != 0) == self.shortcut.ctrl
            && (self.modifiers & ALT_BITS != 0) == self.shortcut.alt
            && (self.modifiers & SHIFT_BITS != 0) == self.shortcut.shift
            && self.modifiers & WIN_BITS == 0
    }

    /// Records a fresh press for the unlock word; true when it completes the word.
    fn completes_word(&mut self, vk: u32) -> bool {
        let Some(word) = self.unlock_word else {
            return false;
        };
        let Some(key) = word_key(vk) else {
            // Anything that is not part of a word (Space, Enter, Backspace, …) starts it over.
            self.typed_len = 0;
            return false;
        };
        let wanted = word.keys();
        if self.typed_len == wanted.len() {
            self.typed.copy_within(1..self.typed_len, 0);
            self.typed_len -= 1;
        }
        self.typed[self.typed_len] = key;
        self.typed_len += 1;
        self.typed[..self.typed_len] == *wanted
    }

    /// `time_ms` is the event tick count (wraps; only differences are used).
    pub fn on_key(&mut self, vk: u32, down: bool, time_ms: u32) -> KeyVerdict {
        if let Some(last) = self.last_event_ms {
            let gap = time_ms.wrapping_sub(last);
            if gap > KEY_IDLE_RESET_MS {
                self.modifiers = 0;
                self.down = KeySet::default();
                self.armed = None;
            }
            if gap > WORD_IDLE_RESET_MS {
                self.typed_len = 0;
            }
        }
        self.last_event_ms = Some(time_ms);

        let is_main = vk == self.shortcut.vk;
        let bit = modifier_bit(vk);

        if down {
            // Only a fresh press counts; the repeat of a key held since the lock began must not
            // unlock again straight away, and a held key must not type the word.
            let fresh = !self.down.contains(vk);
            self.down.insert(vk);
            if let Some(bit) = bit {
                self.modifiers |= bit;
            } else if fresh {
                let shortcut = is_main && self.shortcut_modifiers_held();
                if self.completes_word(vk) || shortcut {
                    self.armed = Some(vk);
                }
            }
            // The completing key is never typed into the foreground program.
            let block = self.block_keyboard || self.armed == Some(vk);
            if block && !self.held_before_lock.contains(vk) {
                self.swallowed.insert(vk);
            }
            if block && fresh && self.armed != Some(vk) {
                self.blocked_presses = self.blocked_presses.saturating_add(1);
            }
            return KeyVerdict { block, unlock: false };
        }

        if let Some(bit) = bit {
            self.modifiers &= !bit;
        }
        self.down.remove(vk);
        let unlock = self.armed == Some(vk);
        if unlock {
            self.armed = None;
        }
        self.held_before_lock.remove(vk);
        KeyVerdict { block: self.swallowed.remove(vk), unlock }
    }
}

/// Listens for the word while unlocked. It never swallows a key and stores none: the only thing
/// it keeps is how many keys of the word have matched so far.
///
/// Stricter than unlocking, because ordinary typing must not lock the PC: the word has to start
/// after a pause or a key that is not a letter or digit (so "lock" is not found in "blocking"),
/// and a letter pressed with Ctrl, Alt or Win is a command, not typing (Ctrl+Y four times is not
/// "yyyy"). The lock begins when the last key is released, so the program in front sees every
/// press together with its release.
#[derive(Debug, Clone)]
pub struct WordWatcher {
    word: UnlockWord,
    /// Keys matched so far; `None` after a wrong key, until the next pause or separator.
    matched: Option<usize>,
    /// Keys currently held, to tell a fresh press from auto-repeat.
    down: KeySet,
    /// The key whose release locks, once the word was completed.
    armed: Option<u32>,
    last_event_ms: Option<u32>,
}

impl WordWatcher {
    pub fn new(word: UnlockWord) -> Self {
        Self { word, matched: Some(0), down: KeySet::default(), armed: None, last_event_ms: None }
    }

    /// `command_key_held` tells whether Ctrl, Alt or Win is down. Returns true when the word was
    /// typed and the lock should begin.
    pub fn on_key(&mut self, vk: u32, down: bool, command_key_held: bool, time_ms: u32) -> bool {
        if self.last_event_ms.is_some_and(|last| time_ms.wrapping_sub(last) > KEY_IDLE_RESET_MS) {
            self.matched = Some(0);
            self.down = KeySet::default();
            self.armed = None;
        }
        self.last_event_ms = Some(time_ms);

        if !down {
            self.down.remove(vk);
            let lock = self.armed == Some(vk);
            if lock {
                self.armed = None;
                self.matched = Some(0);
            }
            return lock;
        }
        let fresh = !self.down.contains(vk);
        self.down.insert(vk);
        // Capital letters are still the word.
        if !fresh || modifier_bit(vk).is_some_and(|bit| bit & SHIFT_BITS != 0) {
            return false;
        }
        let key = if command_key_held { None } else { word_key(vk) };
        self.matched = match (key, self.matched) {
            (None, _) => Some(0),
            (Some(key), Some(count)) if self.word.keys().get(count) == Some(&key) => Some(count + 1),
            (Some(_), _) => None,
        };
        if self.matched == Some(self.word.keys().len()) {
            self.armed = Some(vk);
        }
        false
    }
}

/// One low-level mouse event, reduced to what the policy needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEvent {
    Move,
    Wheel,
    /// `button` is 0 left, 1 right, 2 middle, 3 X1, 4 X2.
    Button { button: u8, down: bool },
}

/// Mouse policy while locked. A button release is swallowed only when its press was (a release
/// alone can still act, for example opening a context menu); a button already held when the lock
/// began keeps its release.
#[derive(Debug, Clone, Copy)]
pub struct MouseTracker {
    block_buttons: bool,
    block_move: bool,
    swallowed_buttons: u8,
    blocked_clicks: u32,
    blocked_scrolls: u32,
}

impl MouseTracker {
    pub fn new(block_buttons: bool, block_move: bool) -> Self {
        Self { block_buttons, block_move, swallowed_buttons: 0, blocked_clicks: 0, blocked_scrolls: 0 }
    }

    pub fn blocked_clicks(&self) -> u32 {
        self.blocked_clicks
    }

    pub fn blocked_scrolls(&self) -> u32 {
        self.blocked_scrolls
    }

    /// Returns whether to swallow the event.
    pub fn on_event(&mut self, event: MouseEvent) -> bool {
        match event {
            MouseEvent::Move => self.block_move,
            MouseEvent::Wheel => {
                if self.block_buttons {
                    self.blocked_scrolls = self.blocked_scrolls.saturating_add(1);
                }
                self.block_buttons
            }
            MouseEvent::Button { button, down } => {
                let bit = 1u8 << (button & 7);
                if down {
                    if self.block_buttons {
                        self.swallowed_buttons |= bit;
                        self.blocked_clicks = self.blocked_clicks.saturating_add(1);
                    }
                    self.block_buttons
                } else {
                    let swallowed = self.swallowed_buttons & bit != 0;
                    self.swallowed_buttons &= !bit;
                    swallowed
                }
            }
        }
    }
}

#[cfg(windows)]
pub use windows_impl::InputLock;

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
        MOD_NOREPEAT, MOD_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer,
        SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
        WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
        WM_RBUTTONUP, WM_SYSKEYDOWN, WM_TIMER, WM_USER, WM_XBUTTONDOWN, WM_XBUTTONUP,
    };

    const HOTKEY_ID: i32 = 1;
    /// A command is waiting in the channel.
    const WM_COMMAND_READY: u32 = WM_APP + 1;
    /// Posted by the keyboard hook when the unlock shortcut was completed.
    const WM_UNLOCK_REQUESTED: u32 = WM_APP + 2;
    /// Posted by the listening hook when the word was typed; `wParam` is the key just released.
    const WM_LOCK_REQUESTED: u32 = WM_APP + 3;
    const REPLY_TIMEOUT: Duration = Duration::from_secs(3);

    enum Command {
        Configure(InputLockConfig, Sender<LockTriggers>),
        Lock(Sender<Result<(), String>>),
        Unlock(Sender<()>),
    }

    struct HookState {
        keys: KeyTracker,
        mouse: MouseTracker,
    }

    thread_local! {
        /// Read by the hook procedures, which run on the hook thread itself.
        static HOOK_STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
        static WATCHER: RefCell<Option<WordWatcher>> = const { RefCell::new(None) };
    }

    /// Handle to the input-lock thread. The lock ends when the process exits.
    pub struct InputLock {
        thread_id: u32,
        commands: Mutex<Sender<Command>>,
        locked: Arc<AtomicBool>,
    }

    impl InputLock {
        /// Starts the hook thread. `on_change` runs on that thread after every lock and unlock
        /// and must return quickly (input is delayed while it runs).
        pub fn start(on_change: impl Fn(LockChange) + Send + 'static) -> PlatformResult<Self> {
            let (command_tx, command_rx) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::channel();
            let locked = Arc::new(AtomicBool::new(false));
            let thread_locked = Arc::clone(&locked);
            std::thread::Builder::new()
                .name("input-lock".into())
                .spawn(move || run(command_rx, ready_tx, thread_locked, Box::new(on_change)))
                .map_err(|e| PlatformError::OperationFailed(format!("input lock thread: {e}")))?;
            let thread_id = ready_rx
                .recv_timeout(REPLY_TIMEOUT)
                .map_err(|_| PlatformError::OperationFailed("input lock thread did not start".into()))?;
            Ok(Self { thread_id, commands: Mutex::new(command_tx), locked })
        }

        pub fn is_locked(&self) -> bool {
            self.locked.load(Ordering::SeqCst)
        }

        fn send(&self, command: Command) -> PlatformResult<()> {
            self.commands
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send(command)
                .map_err(|_| PlatformError::OperationFailed("input lock thread stopped".into()))?;
            unsafe { PostThreadMessageW(self.thread_id, WM_COMMAND_READY, WPARAM(0), LPARAM(0)) }
                .map_err(|e| PlatformError::OperationFailed(format!("input lock wake failed: {e}")))
        }

        /// Applies the configuration, (re)registers the lock hotkey and starts or stops listening
        /// for the word. Has no effect on an active lock, which keeps the configuration it
        /// started with.
        pub fn configure(&self, config: InputLockConfig) -> PlatformResult<LockTriggers> {
            let (reply_tx, reply_rx) = mpsc::channel();
            self.send(Command::Configure(config, reply_tx))?;
            reply_rx
                .recv_timeout(REPLY_TIMEOUT)
                .map_err(|_| PlatformError::OperationFailed("input lock thread did not answer".into()))
        }

        /// Installs the hooks. Fails without locking when a hook cannot be installed.
        pub fn lock(&self) -> PlatformResult<()> {
            let (reply_tx, reply_rx) = mpsc::channel();
            self.send(Command::Lock(reply_tx))?;
            reply_rx
                .recv_timeout(REPLY_TIMEOUT)
                .map_err(|_| PlatformError::OperationFailed("input lock thread did not answer".into()))?
                .map_err(PlatformError::OperationFailed)
        }

        pub fn unlock(&self) -> PlatformResult<()> {
            let (reply_tx, reply_rx) = mpsc::channel();
            self.send(Command::Unlock(reply_tx))?;
            reply_rx
                .recv_timeout(REPLY_TIMEOUT)
                .map_err(|_| PlatformError::OperationFailed("input lock thread did not answer".into()))
        }
    }

    struct Worker {
        config: Option<InputLockConfig>,
        hotkey_registered: bool,
        keyboard_hook: Option<HHOOK>,
        mouse_hook: Option<HHOOK>,
        /// Listens for the word while unlocked; never installed together with the lock's hooks.
        watch_hook: Option<HHOOK>,
        /// Thread timer that drives `refresh_hooks`; 0 while there is no hook.
        refresh_timer: usize,
        locked: Arc<AtomicBool>,
        on_change: Box<dyn Fn(LockChange) + Send>,
    }

    fn module_handle() -> Option<HINSTANCE> {
        unsafe { GetModuleHandleW(None) }.ok().map(|module| HINSTANCE(module.0))
    }

    impl Worker {
        fn configure(&mut self, config: InputLockConfig) -> LockTriggers {
            self.config = Some(config);
            let word = match config.lock_word() {
                None => {
                    self.stop_watching();
                    TriggerStatus::Off
                }
                // Listening resumes with this configuration when the lock ends.
                Some(_) if self.keyboard_hook.is_some() => TriggerStatus::Ready,
                Some(_) if self.start_watching() => TriggerStatus::Ready,
                Some(_) => TriggerStatus::Unavailable,
            };
            LockTriggers { hotkey: self.register_hotkey(&config), word }
        }

        fn register_hotkey(&mut self, config: &InputLockConfig) -> TriggerStatus {
            if self.hotkey_registered {
                let _ = unsafe { UnregisterHotKey(None, HOTKEY_ID) };
                self.hotkey_registered = false;
            }
            if !config.hotkey_enabled {
                return TriggerStatus::Off;
            }
            let mut modifiers = MOD_NOREPEAT;
            if config.shortcut.ctrl {
                modifiers |= MOD_CONTROL;
            }
            if config.shortcut.alt {
                modifiers |= MOD_ALT;
            }
            if config.shortcut.shift {
                modifiers |= MOD_SHIFT;
            }
            let modifiers: HOT_KEY_MODIFIERS = modifiers;
            self.hotkey_registered =
                unsafe { RegisterHotKey(None, HOTKEY_ID, modifiers, config.shortcut.vk) }.is_ok();
            if self.hotkey_registered {
                TriggerStatus::Ready
            } else {
                TriggerStatus::Unavailable
            }
        }

        fn set_refresh_timer(&mut self, interval_ms: Option<u32>) {
            if self.refresh_timer != 0 {
                let _ = unsafe { KillTimer(None, self.refresh_timer) };
            }
            // Without a window the timer posts WM_TIMER to this thread's queue.
            self.refresh_timer = interval_ms.map_or(0, |ms| unsafe { SetTimer(None, 0, ms, None) });
        }

        /// (Re)starts listening for the configured word, from its first letter. Does nothing
        /// when the word should not lock. Returns whether the hook is in place.
        fn start_watching(&mut self) -> bool {
            self.stop_watching();
            let Some(word) = self.config.and_then(|config| config.lock_word()) else {
                return false;
            };
            WATCHER.with(|watcher| *watcher.borrow_mut() = Some(WordWatcher::new(word)));
            match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(watch_proc), module_handle(), 0) } {
                Ok(hook) => {
                    self.watch_hook = Some(hook);
                    self.set_refresh_timer(Some(WATCH_REFRESH_MS));
                    true
                }
                Err(_) => {
                    WATCHER.with(|watcher| *watcher.borrow_mut() = None);
                    false
                }
            }
        }

        fn stop_watching(&mut self) {
            if let Some(hook) = self.watch_hook.take() {
                let _ = unsafe { UnhookWindowsHookEx(hook) };
                self.set_refresh_timer(None);
                WATCHER.with(|watcher| *watcher.borrow_mut() = None);
            }
        }

        /// `released` is a key known to be up although Windows may still report it as held: the
        /// last key of the word, whose release is being delivered right now.
        fn lock(&mut self, released: Option<u32>) -> Result<(), String> {
            if self.keyboard_hook.is_some() {
                return Ok(());
            }
            let Some(config) = self.config.filter(InputLockConfig::blocks_anything) else {
                return Err("input lock is not configured".into());
            };
            let keys = KeyTracker::new(config.shortcut, config.unlock_word, config.block_keyboard, |vk| {
                // The sign bit is set while the key is down.
                let state = unsafe { GetAsyncKeyState(vk as i32) };
                state < 0 && released != Some(vk)
            });
            let mouse = MouseTracker::new(config.block_mouse_buttons, config.freeze_pointer);
            HOOK_STATE.with(|state| *state.borrow_mut() = Some(HookState { keys, mouse }));

            let module = module_handle();
            // The keyboard hook is always installed: it is the only way back out.
            let keyboard = match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0) } {
                Ok(hook) => hook,
                Err(error) => {
                    HOOK_STATE.with(|state| *state.borrow_mut() = None);
                    return Err(format!("keyboard hook failed: {error}"));
                }
            };
            if config.block_mouse_buttons || config.freeze_pointer {
                match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0) } {
                    Ok(hook) => self.mouse_hook = Some(hook),
                    Err(error) => {
                        let _ = unsafe { UnhookWindowsHookEx(keyboard) };
                        HOOK_STATE.with(|state| *state.borrow_mut() = None);
                        return Err(format!("mouse hook failed: {error}"));
                    }
                }
            }
            self.keyboard_hook = Some(keyboard);
            self.stop_watching();
            self.set_refresh_timer(Some(HOOK_REFRESH_MS));
            self.locked.store(true, Ordering::SeqCst);
            (self.on_change)(LockChange::Locked);
            Ok(())
        }

        /// Puts the hooks back at the front of the hook chain. Windows calls the newest
        /// low-level hook first, so a program that installs its own hook after the lock began
        /// (launchers, hotkey tools, input methods) would otherwise handle every key before the
        /// lock can swallow it. The replacement is installed before the old hook is removed, and
        /// no callback runs in between, so nothing slips through and no event is handled twice.
        fn refresh_hooks(&mut self) {
            let module = module_handle();
            if let Some(old) = self.watch_hook {
                if let Ok(new) = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(watch_proc), module, 0) } {
                    let _ = unsafe { UnhookWindowsHookEx(old) };
                    self.watch_hook = Some(new);
                }
            }
            if let Some(old) = self.keyboard_hook {
                if let Ok(new) = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0) } {
                    let _ = unsafe { UnhookWindowsHookEx(old) };
                    self.keyboard_hook = Some(new);
                }
            }
            if let Some(old) = self.mouse_hook {
                if let Ok(new) = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0) } {
                    let _ = unsafe { UnhookWindowsHookEx(old) };
                    self.mouse_hook = Some(new);
                }
            }
        }

        fn unlock(&mut self) {
            let Some(keyboard) = self.keyboard_hook.take() else {
                return;
            };
            let _ = unsafe { UnhookWindowsHookEx(keyboard) };
            if let Some(mouse) = self.mouse_hook.take() {
                let _ = unsafe { UnhookWindowsHookEx(mouse) };
            }
            self.set_refresh_timer(None);
            let stats = HOOK_STATE
                .with(|state| state.borrow_mut().take())
                .map(|state| LockStats {
                    blocked_keys: state.keys.blocked_presses(),
                    blocked_clicks: state.mouse.blocked_clicks(),
                    blocked_scrolls: state.mouse.blocked_scrolls(),
                })
                .unwrap_or_default();
            self.locked.store(false, Ordering::SeqCst);
            self.start_watching();
            (self.on_change)(LockChange::Unlocked(stats));
        }
    }

    fn run(
        commands: Receiver<Command>,
        ready: Sender<u32>,
        locked: Arc<AtomicBool>,
        on_change: Box<dyn Fn(LockChange) + Send>,
    ) {
        let mut message = MSG::default();
        // Create this thread's message queue before its id is handed out, so no posted wake-up
        // is lost.
        let _ = unsafe { PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE) };
        let _ = ready.send(unsafe { GetCurrentThreadId() });

        let mut worker = Worker {
            config: None,
            hotkey_registered: false,
            keyboard_hook: None,
            mouse_hook: None,
            watch_hook: None,
            refresh_timer: 0,
            locked,
            on_change,
        };
        'messages: while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            match message.message {
                WM_HOTKEY => {
                    if worker.keyboard_hook.is_none() {
                        let _ = worker.lock(None);
                    }
                }
                // Left in the queue after listening was switched off, it must not lock any more.
                WM_LOCK_REQUESTED if worker.watch_hook.is_some() => {
                    let _ = worker.lock(Some(message.wParam.0 as u32));
                }
                WM_UNLOCK_REQUESTED => worker.unlock(),
                // A tick left in the queue after an unlock finds no hooks and does nothing.
                WM_TIMER => worker.refresh_hooks(),
                WM_COMMAND_READY => loop {
                    match commands.try_recv() {
                        Ok(Command::Configure(config, reply)) => {
                            let _ = reply.send(worker.configure(config));
                        }
                        Ok(Command::Lock(reply)) => {
                            let _ = reply.send(worker.lock(None));
                        }
                        Ok(Command::Unlock(reply)) => {
                            worker.unlock();
                            let _ = reply.send(());
                        }
                        Err(TryRecvError::Empty) => break,
                        // The handle is gone: nothing could unlock through it any more.
                        Err(TryRecvError::Disconnected) => break 'messages,
                    }
                },
                _ => {}
            }
        }
        worker.unlock();
        worker.stop_watching();
        if worker.hotkey_registered {
            let _ = unsafe { UnregisterHotKey(None, HOTKEY_ID) };
        }
    }

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // Negative codes must be passed on untouched.
        if code >= 0 && lparam.0 != 0 {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let verdict = HOOK_STATE.with(|state| {
                let mut state = state.try_borrow_mut().ok()?;
                Some(state.as_mut()?.keys.on_key(info.vkCode, down, info.time))
            });
            if let Some(verdict) = verdict {
                if verdict.unlock {
                    // Unhooking from inside the callback is not safe; the loop does it next.
                    let _ = PostThreadMessageW(GetCurrentThreadId(), WM_UNLOCK_REQUESTED, WPARAM(0), LPARAM(0));
                }
                if verdict.block {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    /// Passes every key on; see [`WordWatcher`].
    unsafe extern "system" fn watch_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam.0 != 0 {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let command_key_held = [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|vk| GetAsyncKeyState(*vk as i32) < 0);
            let lock = WATCHER.with(|watcher| {
                let mut watcher = watcher.try_borrow_mut().ok()?;
                Some(watcher.as_mut()?.on_key(info.vkCode, down, command_key_held, info.time))
            });
            if lock == Some(true) {
                let vk = WPARAM(info.vkCode as usize);
                let _ = PostThreadMessageW(GetCurrentThreadId(), WM_LOCK_REQUESTED, vk, LPARAM(0));
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam.0 != 0 {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            // The app's own Mouse Jiggler keeps working while the user's mouse is locked.
            if info.dwExtraInfo == crate::pointer_input::OWN_INPUT_TAG {
                return CallNextHookEx(None, code, wparam, lparam);
            }
            // The high word of `mouseData` names the X button (1 or 2).
            let x_button = if (info.mouseData >> 16) & 0xFFFF == 2 { 4 } else { 3 };
            let event = match wparam.0 as u32 {
                WM_MOUSEMOVE => Some(MouseEvent::Move),
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Some(MouseEvent::Wheel),
                WM_LBUTTONDOWN => Some(MouseEvent::Button { button: 0, down: true }),
                WM_LBUTTONUP => Some(MouseEvent::Button { button: 0, down: false }),
                WM_RBUTTONDOWN => Some(MouseEvent::Button { button: 1, down: true }),
                WM_RBUTTONUP => Some(MouseEvent::Button { button: 1, down: false }),
                WM_MBUTTONDOWN => Some(MouseEvent::Button { button: 2, down: true }),
                WM_MBUTTONUP => Some(MouseEvent::Button { button: 2, down: false }),
                WM_XBUTTONDOWN => Some(MouseEvent::Button { button: x_button, down: true }),
                WM_XBUTTONUP => Some(MouseEvent::Button { button: x_button, down: false }),
                _ => None,
            };
            let block = event.and_then(|event| {
                HOOK_STATE.with(|state| {
                    let mut state = state.try_borrow_mut().ok()?;
                    Some(state.as_mut()?.mouse.on_event(event))
                })
            });
            if block == Some(true) {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

/// Exercises the real hook thread. Ignored by default because it blocks mouse buttons for a moment
/// and injects a shortcut into the interactive session; run it by hand after changing the hooks.
#[cfg(all(test, windows))]
mod live_tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, MOUSEEVENTF_MOVE, MOUSEINPUT, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetCursorPos, PeekMessageW, SetCursorPos, SetWindowsHookExW, UnhookWindowsHookEx, HOOKPROC,
        KBDLLHOOKSTRUCT, MSG, PM_REMOVE, WH_KEYBOARD_LL, WM_KEYDOWN,
    };

    const VK_F11: u32 = 0x7A;
    const VK_F13: u32 = 0x7C;
    const WAIT: Duration = Duration::from_secs(3);

    fn key(vk: u32, down: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk as u16),
                    dwFlags: if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP },
                    ..Default::default()
                },
            },
        }
    }

    /// Ctrl+Alt+Shift+F11, pressed and released.
    fn type_shortcut() {
        let sequence = [
            key(VK_LCONTROL, true),
            key(VK_LMENU, true),
            key(VK_LSHIFT, true),
            key(VK_F11, true),
            key(VK_F11, false),
            key(VK_LSHIFT, false),
            key(VK_LMENU, false),
            key(VK_LCONTROL, false),
        ];
        let sent = unsafe { SendInput(&sequence, std::mem::size_of::<INPUT>() as i32) };
        assert_eq!(sent as usize, sequence.len());
    }

    #[test]
    #[ignore = "installs real input hooks and injects a shortcut for a moment"]
    fn locks_and_unlocks_through_the_handle_the_shortcut_and_the_hotkey() {
        let (changes_tx, changes) = mpsc::channel();
        let lock = InputLock::start(move |change| {
            let _ = changes_tx.send(change == LockChange::Locked);
        })
        .expect("hook thread starts");
        // Typing stays untouched; only buttons and wheel are held back while locked.
        let config = InputLockConfig {
            shortcut: LockShortcut { ctrl: true, alt: true, shift: true, vk: VK_F11 },
            unlock_word: None,
            lock_with_word: false,
            hotkey_enabled: true,
            block_keyboard: false,
            block_mouse_buttons: true,
            freeze_pointer: false,
        };
        let triggers = lock.configure(config).expect("configure answers");
        assert_ne!(triggers.hotkey, TriggerStatus::Off);
        assert_eq!(triggers.word, TriggerStatus::Off);

        lock.lock().expect("hooks install");
        assert_eq!(changes.recv_timeout(WAIT), Ok(true));
        assert!(lock.is_locked());
        lock.unlock().expect("unlock answers");
        assert_eq!(changes.recv_timeout(WAIT), Ok(false));
        assert!(!lock.is_locked());

        lock.lock().expect("hooks install again");
        assert_eq!(changes.recv_timeout(WAIT), Ok(true));
        type_shortcut();
        assert_eq!(changes.recv_timeout(WAIT), Ok(false), "the shortcut unlocks");
        assert!(!lock.is_locked());

        if triggers.hotkey == TriggerStatus::Ready {
            type_shortcut();
            assert_eq!(changes.recv_timeout(WAIT), Ok(true), "the hotkey locks");
            type_shortcut();
            assert_eq!(changes.recv_timeout(WAIT), Ok(false), "the shortcut unlocks again");
        }
    }

    fn send(inputs: &[INPUT]) {
        let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
        assert_eq!(sent as usize, inputs.len());
        std::thread::sleep(Duration::from_millis(80));
    }

    fn is_down(vk: u32) -> bool {
        let state = unsafe { GetAsyncKeyState(vk as i32) };
        state < 0
    }

    fn press(vk: u32) {
        send(&[key(vk, true)]);
        send(&[key(vk, false)]);
    }

    /// Windows drops injected keys while an elevated window is in front of a non-elevated
    /// process, and the keyboard tests cannot tell that apart from a working lock.
    fn injected_keys_arrive() -> bool {
        send(&[key(VK_F13, true)]);
        let arrived = is_down(VK_F13);
        send(&[key(VK_F13, false)]);
        if !arrived {
            eprintln!("skipped: an elevated window is in front, so injected keys are dropped");
        }
        arrived
    }

    fn keyboard_only() -> InputLockConfig {
        InputLockConfig {
            shortcut: LockShortcut { ctrl: true, alt: true, shift: true, vk: VK_F11 },
            unlock_word: None,
            lock_with_word: false,
            hotkey_enabled: false,
            block_keyboard: true,
            block_mouse_buttons: false,
            freeze_pointer: false,
        }
    }

    #[test]
    #[ignore = "installs a real keyboard hook and presses the Windows key for a moment"]
    fn a_keyboard_lock_swallows_ordinary_keys_and_the_windows_key() {
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        const VK_ESCAPE: u32 = 0x1B;

        let (changes_tx, changes) = mpsc::channel();
        let lock = InputLock::start(move |change| {
            let _ = changes_tx.send(change);
        })
        .expect("hook thread starts");
        lock.configure(keyboard_only()).expect("configure answers");
        if !injected_keys_arrive() {
            return;
        }
        lock.lock().expect("hooks install");
        assert_eq!(changes.recv_timeout(WAIT), Ok(LockChange::Locked));
        let before = unsafe { GetForegroundWindow() };

        // A swallowed press never reaches the system key state.
        send(&[key(VK_F13, true)]);
        let ordinary_seen = is_down(VK_F13);
        send(&[key(VK_F13, false)]);
        send(&[key(VK_LWIN, true)]);
        let windows_seen = is_down(VK_LWIN);
        send(&[key(VK_LWIN, false)]);
        std::thread::sleep(Duration::from_millis(900));
        let after = unsafe { GetForegroundWindow() };

        lock.unlock().expect("unlock answers");
        if after != before {
            // Start opened: close it again before failing.
            press(VK_ESCAPE);
        }
        assert!(!ordinary_seen, "an ordinary key reached the system");
        assert!(!windows_seen, "the Windows key reached the system");
        assert_eq!(before, after, "the foreground window changed (Start opened, or the user switched windows)");
        let stats = LockStats { blocked_keys: 2, blocked_clicks: 0, blocked_scrolls: 0 };
        assert_eq!(changes.recv_timeout(WAIT), Ok(LockChange::Unlocked(stats)));
    }

    static FOREIGN_HOOK_SAW: AtomicU32 = AtomicU32::new(0);

    /// Stands in for another program's keyboard hook (a launcher, a hotkey tool, an input method).
    unsafe extern "system" fn foreign_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam.0 != 0 {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if info.vkCode == VK_F13 && wparam.0 as u32 == WM_KEYDOWN {
                FOREIGN_HOOK_SAW.fetch_add(1, Ordering::SeqCst);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    /// Runs a keyboard hook on its own thread until the returned closure is called.
    fn run_hook(procedure: HOOKPROC) -> impl FnOnce() {
        let (ready_tx, ready) = mpsc::channel();
        let (done_tx, done) = mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, procedure, None, 0) }.expect("the test hook installs");
            let _ = ready_tx.send(());
            // Low-level hooks are called while their thread pumps messages.
            let mut message = MSG::default();
            while done.try_recv().is_err() {
                while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {}
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        });
        ready.recv_timeout(WAIT).expect("the test hook is ready");
        move || {
            let _ = done_tx.send(());
            let _ = thread.join();
        }
    }

    const TEST_TAG: usize = 0x5043_5450;

    /// Keeps the test's own letters out of the program in front.
    unsafe extern "system" fn sink_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam.0 != 0 && (*(lparam.0 as *const KBDLLHOOKSTRUCT)).dwExtraInfo == TEST_TAG {
            return LRESULT(1);
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    /// Types `7` as often as asked, tagged for `sink_proc`.
    fn type_sevens(count: usize) {
        for _ in 0..count {
            for down in [true, false] {
                let mut input = key(u32::from(b'7'), down);
                input.Anonymous.ki.dwExtraInfo = TEST_TAG;
                send(&[input]);
            }
        }
    }

    #[test]
    #[ignore = "installs real keyboard hooks and blocks the keyboard for about two seconds"]
    fn typing_the_word_locks_and_typing_it_again_unlocks() {
        if !injected_keys_arrive() {
            return;
        }
        // Installed first, so it is called after the lock's hooks.
        let stop_sink = run_hook(Some(sink_proc));
        let (changes_tx, changes) = mpsc::channel();
        let lock = InputLock::start(move |change| {
            let _ = changes_tx.send(change == LockChange::Locked);
        })
        .expect("hook thread starts");
        let config = InputLockConfig {
            unlock_word: UnlockWord::new(&[u32::from(b'7'); 4]),
            lock_with_word: true,
            ..keyboard_only()
        };
        assert_eq!(lock.configure(config).expect("configure answers").word, TriggerStatus::Ready);

        let mut seen = Vec::new();
        // Twice: listening has to resume after an unlock.
        for _ in 0..4 {
            type_sevens(4);
            seen.push(changes.recv_timeout(WAIT));
        }
        let off = lock.configure(InputLockConfig { lock_with_word: false, ..config }).expect("configure answers");
        type_sevens(4);
        let after_off = changes.recv_timeout(Duration::from_millis(300));
        lock.unlock().expect("unlock answers");
        stop_sink();

        assert_eq!(seen, [Ok(true), Ok(false), Ok(true), Ok(false)]);
        assert_eq!(off.word, TriggerStatus::Off);
        assert!(after_off.is_err(), "the word no longer locks once that is switched off");
    }

    /// Moves the pointer like a mouse would and reports whether it went anywhere.
    fn pointer_moves() -> bool {
        let position = || {
            let mut point = Default::default();
            unsafe { GetCursorPos(&mut point) }.expect("the pointer position can be read");
            point
        };
        let before = position();
        let dx = if before.x > 200 { -40 } else { 40 };
        let mouse = MOUSEINPUT { dx, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() };
        send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: mouse } }]);
        let after = position();
        let _ = unsafe { SetCursorPos(before.x, before.y) };
        before != after
    }

    #[test]
    #[ignore = "blocks the keyboard and mouse for a moment and moves the pointer"]
    fn the_pointer_moves_while_locked_unless_it_is_frozen() {
        if !pointer_moves() {
            eprintln!("skipped: an elevated window is in front, so injected movement is dropped");
            return;
        }
        let lock = InputLock::start(|_| {}).expect("hook thread starts");
        let config = InputLockConfig { block_mouse_buttons: true, ..keyboard_only() };
        let moves_when = |freeze_pointer| {
            lock.configure(InputLockConfig { freeze_pointer, ..config }).expect("configure answers");
            lock.lock().expect("hooks install");
            let moved = pointer_moves();
            lock.unlock().expect("unlock answers");
            moved
        };
        assert!(moves_when(false), "the pointer keeps moving while clicks are blocked");
        assert!(!moves_when(true), "a frozen pointer stays where it is");
    }

    #[test]
    #[ignore = "installs real keyboard hooks and blocks the keyboard for about two seconds"]
    fn a_hook_installed_after_the_lock_began_is_overtaken_by_the_refresh() {
        let lock = InputLock::start(|_| {}).expect("hook thread starts");
        lock.configure(keyboard_only()).expect("configure answers");
        if !injected_keys_arrive() {
            return;
        }
        lock.lock().expect("hooks install");

        let stop_foreign = run_hook(Some(foreign_proc));

        FOREIGN_HOOK_SAW.store(0, Ordering::SeqCst);
        press(VK_F13);
        let seen_while_in_front = FOREIGN_HOOK_SAW.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(u64::from(HOOK_REFRESH_MS) + 400));
        press(VK_F13);
        let seen_after_refresh = FOREIGN_HOOK_SAW.load(Ordering::SeqCst) - seen_while_in_front;

        lock.unlock().expect("unlock answers");
        stop_foreign();
        assert_eq!(seen_while_in_front, 1, "a newer hook is called before the lock");
        assert_eq!(seen_after_refresh, 0, "after a refresh the lock swallows the key first");
    }
}

/// Non-Windows builds have no input lock; every call reports `Unsupported`.
#[cfg(not(windows))]
pub struct InputLock;

#[cfg(not(windows))]
impl InputLock {
    pub fn start(_on_change: impl Fn(LockChange) + Send + 'static) -> PlatformResult<Self> {
        Err(PlatformError::Unsupported)
    }
    pub fn is_locked(&self) -> bool {
        false
    }
    pub fn configure(&self, _config: InputLockConfig) -> PlatformResult<LockTriggers> {
        Err(PlatformError::Unsupported)
    }
    pub fn lock(&self) -> PlatformResult<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn unlock(&self) -> PlatformResult<()> {
        Err(PlatformError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_L: u32 = 0x4C;
    const VK_A: u32 = 0x41;

    fn shortcut() -> LockShortcut {
        LockShortcut { ctrl: true, alt: true, shift: false, vk: VK_L }
    }

    fn tracker(block_keyboard: bool, held: &[u32]) -> KeyTracker {
        let held = held.to_vec();
        KeyTracker::new(shortcut(), None, block_keyboard, move |vk| held.contains(&vk))
    }

    const VK_Y: u32 = 0x59;
    const VK_E: u32 = 0x45;
    const VK_S: u32 = 0x53;
    const VK_1: u32 = 0x31;
    const VK_NUMPAD1: u32 = 0x61;
    const VK_SPACE: u32 = 0x20;

    fn word_tracker(word: &[u32], block_keyboard: bool, held: &[u32]) -> KeyTracker {
        let held = held.to_vec();
        KeyTracker::new(shortcut(), UnlockWord::new(word), block_keyboard, move |vk| held.contains(&vk))
    }

    /// Press and release each key in turn, 100 ms apart; returns the last release verdict.
    fn type_keys(keys: &mut KeyTracker, sequence: &[u32], start_ms: u32) -> KeyVerdict {
        let mut last = KeyVerdict { block: false, unlock: false };
        for (index, vk) in sequence.iter().enumerate() {
            let at = start_ms + index as u32 * 100;
            assert!(!keys.on_key(*vk, true, at).unlock, "a press never unlocks by itself");
            last = keys.on_key(*vk, false, at + 40);
        }
        last
    }

    #[test]
    fn unlock_word_accepts_only_letters_and_digits_within_the_limit() {
        assert!(UnlockWord::new(&[VK_Y, VK_E, VK_S, VK_1]).is_some());
        assert!(UnlockWord::new(&[]).is_none());
        assert!(UnlockWord::new(&[VK_Y, VK_SPACE]).is_none());
        assert!(UnlockWord::new(&[VK_Y, VK_NUMPAD1]).is_none());
        assert!(UnlockWord::new(&[VK_Y; UNLOCK_WORD_MAX_KEYS]).is_some());
        assert!(UnlockWord::new(&[VK_Y; UNLOCK_WORD_MAX_KEYS + 1]).is_none());
    }

    #[test]
    fn typing_the_word_unlocks_on_release_of_its_last_key() {
        let mut keys = word_tracker(&[VK_Y, VK_E, VK_S], true, &[]);
        assert!(blocked(keys.on_key(VK_Y, true, 10)));
        assert!(blocked(keys.on_key(VK_Y, false, 50)));
        assert!(blocked(keys.on_key(VK_E, true, 110)));
        assert!(blocked(keys.on_key(VK_E, false, 150)));
        assert!(blocked(keys.on_key(VK_S, true, 210)));
        assert_eq!(keys.on_key(VK_S, false, 250), KeyVerdict { block: true, unlock: true });
    }

    #[test]
    fn the_word_is_found_at_the_end_of_other_typing() {
        let mut keys = word_tracker(&[VK_Y, VK_E, VK_S], true, &[]);
        assert!(!type_keys(&mut keys, &[VK_A, VK_Y, VK_Y], 0).unlock);
        assert!(type_keys(&mut keys, &[VK_E, VK_S], 1000).unlock);
    }

    #[test]
    fn a_wrong_key_or_a_separator_breaks_the_word() {
        let mut keys = word_tracker(&[VK_Y, VK_E, VK_S], true, &[]);
        assert!(!type_keys(&mut keys, &[VK_Y, VK_E, VK_A, VK_S], 0).unlock);
        assert!(!type_keys(&mut keys, &[VK_Y, VK_E, VK_SPACE, VK_S], 1000).unlock);
        assert!(type_keys(&mut keys, &[VK_Y, VK_E, VK_S], 2000).unlock);
    }

    #[test]
    fn a_repeated_letter_word_needs_separate_presses() {
        let mut keys = word_tracker(&[VK_Y; 4], true, &[]);
        // Holding the key auto-repeats; that is one press, not four.
        for at in [10, 300, 330, 360, 390, 420] {
            assert!(blocked(keys.on_key(VK_Y, true, at)));
        }
        assert!(!keys.on_key(VK_Y, false, 450).unlock);
        // Three more deliberate presses complete it.
        assert!(type_keys(&mut keys, &[VK_Y, VK_Y, VK_Y], 600).unlock);
    }

    #[test]
    fn a_long_pause_starts_the_word_over() {
        let mut keys = word_tracker(&[VK_Y, VK_E, VK_S], true, &[]);
        type_keys(&mut keys, &[VK_Y, VK_E], 0);
        let later = 200 + WORD_IDLE_RESET_MS + 1;
        assert!(!type_keys(&mut keys, &[VK_S], later).unlock);
        assert!(type_keys(&mut keys, &[VK_Y, VK_E, VK_S], later + 500).unlock);
    }

    #[test]
    fn keypad_digits_count_and_shift_does_not_matter() {
        let mut keys = word_tracker(&[VK_Y, VK_1], true, &[]);
        keys.on_key(VK_LSHIFT, true, 0);
        assert!(type_keys(&mut keys, &[VK_Y, VK_NUMPAD1], 10).unlock);
    }

    #[test]
    fn a_key_held_when_the_lock_began_does_not_start_the_word() {
        let mut keys = word_tracker(&[VK_Y, VK_Y], true, &[VK_Y]);
        // Repeat of the held key, then its release.
        assert!(blocked(keys.on_key(VK_Y, true, 10)));
        assert_eq!(keys.on_key(VK_Y, false, 20), KeyVerdict { block: false, unlock: false });
        assert!(type_keys(&mut keys, &[VK_Y, VK_Y], 100).unlock);
    }

    #[test]
    fn mouse_only_lock_passes_the_word_except_its_last_key() {
        let mut keys = word_tracker(&[VK_Y, VK_E, VK_S], false, &[]);
        assert!(!blocked(keys.on_key(VK_Y, true, 10)));
        assert!(!blocked(keys.on_key(VK_Y, false, 50)));
        assert!(!blocked(keys.on_key(VK_E, true, 110)));
        assert!(!blocked(keys.on_key(VK_E, false, 150)));
        assert!(blocked(keys.on_key(VK_S, true, 210)));
        assert_eq!(keys.on_key(VK_S, false, 250), KeyVerdict { block: true, unlock: true });
    }

    #[test]
    fn the_shortcut_still_unlocks_when_a_word_is_set() {
        let mut keys = word_tracker(&[VK_Y, VK_E, VK_S], true, &[]);
        keys.on_key(VK_LCONTROL, true, 10);
        keys.on_key(VK_LMENU, true, 20);
        keys.on_key(VK_L, true, 30);
        assert!(keys.on_key(VK_L, false, 40).unlock);
    }

    /// Types `sequence` into the watcher, 100 ms per key; true when the lock was asked for.
    fn watch(watcher: &mut WordWatcher, sequence: &[u32], command_key: bool, start_ms: u32) -> bool {
        let mut lock = false;
        for (index, vk) in sequence.iter().enumerate() {
            let at = start_ms + index as u32 * 100;
            assert!(!watcher.on_key(*vk, true, command_key, at), "a press alone never locks");
            lock |= watcher.on_key(*vk, false, command_key, at + 40);
        }
        lock
    }

    fn watcher(word: &[u32]) -> WordWatcher {
        WordWatcher::new(UnlockWord::new(word).unwrap())
    }

    #[test]
    fn typing_the_word_locks_also_when_it_repeats_one_letter() {
        assert!(watch(&mut watcher(&[VK_Y, VK_E, VK_S]), &[VK_Y, VK_E, VK_S], false, 10));
        let mut same = watcher(&[VK_Y; 4]);
        assert!(!watch(&mut same, &[VK_Y; 3], false, 10));
        assert!(watch(&mut same, &[VK_Y], false, 400));
        // It starts from the first letter again.
        assert!(!watch(&mut same, &[VK_Y; 3], false, 600));
    }

    #[test]
    fn the_word_inside_a_longer_word_does_not_lock() {
        const VK_SPACE: u32 = 0x20;
        let mut keys = watcher(&[VK_Y, VK_E, VK_S]);
        assert!(!watch(&mut keys, &[VK_A, VK_Y, VK_E, VK_S], false, 10));
        // A separator or a pause starts a new word.
        assert!(watch(&mut keys, &[VK_SPACE, VK_Y, VK_E, VK_S], false, 1000));
        assert!(!watch(&mut keys, &[VK_A], false, 2000));
        assert!(watch(&mut keys, &[VK_Y, VK_E, VK_S], false, 2040 + KEY_IDLE_RESET_MS + 1));
    }

    #[test]
    fn commands_held_keys_and_slow_presses_do_not_lock() {
        let mut keys = watcher(&[VK_Y; 4]);
        assert!(!watch(&mut keys, &[VK_Y; 8], true, 10), "Ctrl+Y is redo, not typing");
        for at in (2000..4000).step_by(30) {
            assert!(!keys.on_key(VK_Y, true, false, at));
        }
        assert!(!keys.on_key(VK_Y, false, false, 4000), "a held key is one press");
        let mut keys = watcher(&[VK_Y; 4]);
        for n in 0..6 {
            assert!(!watch(&mut keys, &[VK_Y], false, 10 + n * (KEY_IDLE_RESET_MS + 100)));
        }
    }

    #[test]
    fn capitals_and_keypad_digits_lock_too() {
        let mut keys = watcher(&[VK_Y, VK_1]);
        keys.on_key(VK_LSHIFT, true, false, 10);
        keys.on_key(VK_Y, true, false, 20);
        keys.on_key(VK_Y, false, false, 30);
        keys.on_key(VK_LSHIFT, false, false, 40);
        assert!(watch(&mut keys, &[0x61], false, 50));
    }

    #[test]
    fn the_word_is_listened_for_only_when_asked() {
        let config = InputLockConfig {
            shortcut: shortcut(),
            unlock_word: UnlockWord::new(&[VK_Y; 4]),
            lock_with_word: false,
            hotkey_enabled: false,
            block_keyboard: true,
            block_mouse_buttons: true,
            freeze_pointer: false,
        };
        assert_eq!(config.lock_word(), None);
        assert_eq!(InputLockConfig { lock_with_word: true, ..config }.lock_word(), config.unlock_word);
        assert_eq!(InputLockConfig { lock_with_word: true, unlock_word: None, ..config }.lock_word(), None);
    }

    fn blocked(verdict: KeyVerdict) -> bool {
        assert!(!verdict.unlock);
        verdict.block
    }

    #[test]
    fn ordinary_keys_are_swallowed_press_and_release() {
        let mut keys = tracker(true, &[]);
        assert!(blocked(keys.on_key(VK_A, true, 10)));
        assert!(blocked(keys.on_key(VK_A, false, 20)));
        assert!(blocked(keys.on_key(VK_LWIN, true, 30)));
        assert!(blocked(keys.on_key(VK_LWIN, false, 40)));
    }

    #[test]
    fn shortcut_unlocks_on_release_of_the_main_key() {
        let mut keys = tracker(true, &[]);
        assert!(blocked(keys.on_key(VK_LCONTROL, true, 10)));
        assert!(blocked(keys.on_key(VK_LMENU, true, 20)));
        assert!(blocked(keys.on_key(VK_L, true, 30)));
        // Auto-repeat while held changes nothing.
        assert!(blocked(keys.on_key(VK_L, true, 60)));
        assert_eq!(keys.on_key(VK_L, false, 90), KeyVerdict { block: true, unlock: true });
    }

    #[test]
    fn wrong_or_extra_modifiers_do_not_unlock() {
        let mut keys = tracker(true, &[]);
        keys.on_key(VK_LCONTROL, true, 10);
        keys.on_key(VK_L, true, 20);
        assert_eq!(keys.on_key(VK_L, false, 30), KeyVerdict { block: true, unlock: false });

        // Ctrl+Alt+Shift+L is not Ctrl+Alt+L.
        keys.on_key(VK_LMENU, true, 40);
        keys.on_key(VK_RSHIFT, true, 50);
        keys.on_key(VK_L, true, 60);
        assert!(!keys.on_key(VK_L, false, 70).unlock);

        // Releasing Shift makes the next fresh press count.
        keys.on_key(VK_RSHIFT, false, 80);
        keys.on_key(VK_L, true, 90);
        assert!(keys.on_key(VK_L, false, 100).unlock);
    }

    #[test]
    fn keys_held_when_the_lock_began_keep_their_release_and_do_not_unlock() {
        // Locked by the hotkey itself: Ctrl+Alt+L are still physically down.
        let mut keys = tracker(true, &[VK_LCONTROL, VK_LMENU, VK_L]);
        // The repeat is swallowed but must not arm the shortcut.
        assert!(blocked(keys.on_key(VK_L, true, 10)));
        assert_eq!(keys.on_key(VK_L, false, 20), KeyVerdict { block: false, unlock: false });
        assert!(!blocked(keys.on_key(VK_LMENU, false, 30)));
        assert!(!blocked(keys.on_key(VK_LCONTROL, false, 40)));
        // A second, deliberate press unlocks.
        keys.on_key(VK_LCONTROL, true, 50);
        keys.on_key(VK_LMENU, true, 60);
        keys.on_key(VK_L, true, 70);
        assert!(keys.on_key(VK_L, false, 80).unlock);
    }

    #[test]
    fn right_and_left_modifiers_are_tracked_separately() {
        let mut keys = tracker(true, &[]);
        keys.on_key(VK_LCONTROL, true, 10);
        keys.on_key(VK_RCONTROL, true, 20);
        keys.on_key(VK_LCONTROL, false, 30);
        keys.on_key(VK_RMENU, true, 40);
        keys.on_key(VK_L, true, 50);
        assert!(keys.on_key(VK_L, false, 60).unlock);
    }

    #[test]
    fn missed_releases_are_forgotten_after_an_idle_gap() {
        let mut keys = tracker(true, &[]);
        // Shift goes down, its release is never seen (secure desktop).
        keys.on_key(VK_LSHIFT, true, 10);
        let later = 10 + KEY_IDLE_RESET_MS + 1;
        keys.on_key(VK_LCONTROL, true, later);
        keys.on_key(VK_LMENU, true, later + 10);
        keys.on_key(VK_L, true, later + 20);
        assert!(keys.on_key(VK_L, false, later + 30).unlock);
    }

    #[test]
    fn idle_reset_survives_tick_count_wraparound() {
        let mut keys = tracker(true, &[]);
        keys.on_key(VK_LCONTROL, true, u32::MAX - 5);
        keys.on_key(VK_LMENU, true, 4);
        keys.on_key(VK_L, true, 20);
        assert!(keys.on_key(VK_L, false, 30).unlock);
    }

    #[test]
    fn mouse_only_lock_passes_typing_but_still_takes_the_shortcut() {
        let mut keys = tracker(false, &[]);
        assert!(!blocked(keys.on_key(VK_A, true, 10)));
        assert!(!blocked(keys.on_key(VK_A, false, 20)));
        assert!(!blocked(keys.on_key(VK_LCONTROL, true, 30)));
        assert!(!blocked(keys.on_key(VK_LMENU, true, 40)));
        // The main key of the shortcut is not typed into the foreground program.
        assert!(blocked(keys.on_key(VK_L, true, 50)));
        assert_eq!(keys.on_key(VK_L, false, 60), KeyVerdict { block: true, unlock: true });
    }

    #[test]
    fn out_of_range_key_codes_are_handled() {
        let mut keys = tracker(true, &[]);
        assert!(blocked(keys.on_key(0x1FF, true, 10)));
        assert!(!blocked(keys.on_key(0x1FF, false, 20)));
    }

    #[test]
    fn mouse_buttons_wheel_and_movement_follow_their_switches() {
        let mut mouse = MouseTracker::new(true, false);
        assert!(!mouse.on_event(MouseEvent::Move));
        assert!(mouse.on_event(MouseEvent::Wheel));
        assert!(mouse.on_event(MouseEvent::Button { button: 0, down: true }));
        assert!(mouse.on_event(MouseEvent::Button { button: 0, down: false }));

        let mut mouse = MouseTracker::new(false, true);
        assert!(mouse.on_event(MouseEvent::Move));
        assert!(!mouse.on_event(MouseEvent::Wheel));
        assert!(!mouse.on_event(MouseEvent::Button { button: 1, down: true }));
        assert!(!mouse.on_event(MouseEvent::Button { button: 1, down: false }));
    }

    #[test]
    fn blocked_input_is_counted_without_repeats_or_the_unlock_keys() {
        let mut keys = tracker(true, &[]);
        keys.on_key(VK_A, true, 10);
        keys.on_key(VK_A, true, 40);
        keys.on_key(VK_A, false, 60);
        keys.on_key(VK_LWIN, true, 80);
        keys.on_key(VK_LWIN, false, 90);
        assert_eq!(keys.blocked_presses(), 2, "auto-repeat is one press");
        // The shortcut's modifiers count as swallowed presses; the key that unlocks does not.
        for vk in [VK_LCONTROL, VK_LMENU, VK_L] {
            keys.on_key(vk, true, 100);
        }
        assert_eq!(keys.blocked_presses(), 4);

        let mut keys = tracker(false, &[]);
        keys.on_key(VK_A, true, 10);
        assert_eq!(keys.blocked_presses(), 0, "a mouse-only lock swallows no typing");

        let mut mouse = MouseTracker::new(true, false);
        mouse.on_event(MouseEvent::Move);
        mouse.on_event(MouseEvent::Wheel);
        mouse.on_event(MouseEvent::Wheel);
        mouse.on_event(MouseEvent::Button { button: 2, down: true });
        mouse.on_event(MouseEvent::Button { button: 2, down: false });
        assert_eq!((mouse.blocked_clicks(), mouse.blocked_scrolls()), (1, 2));

        let mut mouse = MouseTracker::new(false, true);
        mouse.on_event(MouseEvent::Wheel);
        mouse.on_event(MouseEvent::Button { button: 0, down: true });
        assert_eq!((mouse.blocked_clicks(), mouse.blocked_scrolls()), (0, 0));
    }

    #[test]
    fn a_button_held_when_the_lock_began_keeps_its_release() {
        let mut mouse = MouseTracker::new(true, true);
        // Left was pressed before the lock: only its release arrives.
        assert!(!mouse.on_event(MouseEvent::Button { button: 0, down: false }));
        // X1 and X2 are independent.
        assert!(mouse.on_event(MouseEvent::Button { button: 3, down: true }));
        assert!(!mouse.on_event(MouseEvent::Button { button: 4, down: false }));
        assert!(mouse.on_event(MouseEvent::Button { button: 3, down: false }));
    }
}
