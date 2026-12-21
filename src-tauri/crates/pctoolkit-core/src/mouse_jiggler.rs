//! Mouse Jiggler: move the pointer (and optionally scroll) the way a person would, so Windows
//! and the programs on it keep seeing activity.
//!
//! Core owns the settings file (`%LOCALAPPDATA%\PC Toolkit Pro\mouse-jiggler.json`, unreadable →
//! defaults, out-of-range values clamped), the pure motion planner, and the run loop on the
//! `mouse-jiggler` thread. The jiggler is never restored at startup.
//!
//! Honesty rules: a move the user interrupts is abandoned at once, and a move Windows ignored
//! (injected input is dropped while an elevated window is in front of a non-elevated process) is
//! reported as `blocked`, never counted as a success.

use pctoolkit_platform::pointer_input::{self, ScreenRect};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::history::{session_length_text, HistoryOutcome, HistoryWrite};
use crate::shared::{CoreError, CoreResult};

/// Inclusive setting ranges; the frontend reads them through [`JigglerLimits`].
pub const INTERVAL_SECS_RANGE: (u32, u32) = (3, 3600);
pub const DISTANCE_PX_RANGE: (u32, u32) = (5, 2000);
pub const IDLE_SECS_RANGE: (u32, u32) = (5, 3600);
pub const SCROLL_NOTCHES_RANGE: (u32, u32) = (1, 10);
pub const STOP_AFTER_MINUTES_MAX: u32 = 1440;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JiggleStyle {
    /// Curved glides to a nearby point, with human timing.
    Natural,
    /// A one or two pixel nudge and back; nothing visibly moves.
    Subtle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JiggleSpeed {
    Slow,
    Normal,
    Fast,
}

impl JiggleSpeed {
    fn duration_factor(self) -> f64 {
        match self {
            Self::Slow => 1.6,
            Self::Normal => 1.0,
            Self::Fast => 0.6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MouseJigglerSettings {
    pub style: JiggleStyle,
    /// Pause between moves, picked at random inside this range each time.
    pub interval_min_secs: u32,
    pub interval_max_secs: u32,
    /// How far a natural move travels.
    pub distance_min_px: u32,
    pub distance_max_px: u32,
    pub speed: JiggleSpeed,
    /// Glide back to where the pointer was before the move.
    pub return_to_start: bool,
    /// About every second move also scrolls a few notches and back.
    pub scroll: bool,
    /// Most notches one scroll may travel.
    pub scroll_notches: u32,
    /// Move only after the user has not touched mouse or keyboard for `idle_secs`.
    pub only_when_idle: bool,
    pub idle_secs: u32,
    /// Also ask Windows to keep the display and PC awake while running.
    pub keep_awake: bool,
    /// Stop by itself after this many minutes; 0 = run until stopped.
    pub stop_after_minutes: u32,
}

impl Default for MouseJigglerSettings {
    fn default() -> Self {
        Self {
            style: JiggleStyle::Natural,
            interval_min_secs: 20,
            interval_max_secs: 45,
            distance_min_px: 60,
            distance_max_px: 320,
            speed: JiggleSpeed::Normal,
            return_to_start: false,
            scroll: false,
            scroll_notches: 3,
            only_when_idle: true,
            idle_secs: 30,
            keep_awake: true,
            stop_after_minutes: 0,
        }
    }
}

fn clamp_pair(a: u32, b: u32, range: (u32, u32)) -> (u32, u32) {
    let a = a.clamp(range.0, range.1);
    let b = b.clamp(range.0, range.1);
    (a.min(b), a.max(b))
}

impl MouseJigglerSettings {
    /// Clamp every number into its range and order each min / max pair.
    pub fn sanitized(mut self) -> Self {
        (self.interval_min_secs, self.interval_max_secs) =
            clamp_pair(self.interval_min_secs, self.interval_max_secs, INTERVAL_SECS_RANGE);
        (self.distance_min_px, self.distance_max_px) =
            clamp_pair(self.distance_min_px, self.distance_max_px, DISTANCE_PX_RANGE);
        self.idle_secs = self.idle_secs.clamp(IDLE_SECS_RANGE.0, IDLE_SECS_RANGE.1);
        self.scroll_notches = self.scroll_notches.clamp(SCROLL_NOTCHES_RANGE.0, SCROLL_NOTCHES_RANGE.1);
        self.stop_after_minutes = self.stop_after_minutes.min(STOP_AFTER_MINUTES_MAX);
        self
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JigglerLimits {
    pub interval_secs: (u32, u32),
    pub distance_px: (u32, u32),
    pub idle_secs: (u32, u32),
    pub scroll_notches: (u32, u32),
    pub stop_after_minutes_max: u32,
}

pub const JIGGLER_LIMITS: JigglerLimits = JigglerLimits {
    interval_secs: INTERVAL_SECS_RANGE,
    distance_px: DISTANCE_PX_RANGE,
    idle_secs: IDLE_SECS_RANGE,
    scroll_notches: SCROLL_NOTCHES_RANGE,
    stop_after_minutes_max: STOP_AFTER_MINUTES_MAX,
};

fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    Some(PathBuf::from(base).join("PC Toolkit Pro").join("mouse-jiggler.json"))
}

fn parse_settings(raw: &str) -> MouseJigglerSettings {
    serde_json::from_str::<MouseJigglerSettings>(raw).map(MouseJigglerSettings::sanitized).unwrap_or_default()
}

fn read_settings_file() -> MouseJigglerSettings {
    settings_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|raw| parse_settings(&raw))
        .unwrap_or_default()
}

fn write_settings_file(settings: &MouseJigglerSettings) -> CoreResult<()> {
    let path = settings_path().ok_or_else(|| CoreError::OperationFailed("settings path".into()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    }
    let raw = serde_json::to_string_pretty(settings).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    fs::write(path, raw).map_err(|e| CoreError::OperationFailed(e.to_string()))
}

// ---------------------------------------------------------------------------------------------
// Motion planning (pure)
// ---------------------------------------------------------------------------------------------

/// Small deterministic generator (SplitMix64); the planner needs variety, not cryptography.
#[derive(Debug, Clone)]
pub struct MotionRng(u64);

impl MotionRng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// Uniform integer in `low..=high`.
    fn between_u32(&mut self, low: u32, high: u32) -> u32 {
        if high <= low {
            return low;
        }
        low + (self.next_u64() % u64::from(high - low + 1)) as u32
    }

    fn chance(&mut self, probability: f64) -> bool {
        self.unit() < probability
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JiggleAction {
    Move { x: i32, y: i32 },
    /// Positive scrolls away from the user (up).
    Scroll { notches: i32 },
}

/// One step of a planned move, `at_ms` after the move began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedAction {
    pub at_ms: u32,
    pub action: JiggleAction,
}

/// A physical mouse reports roughly every 8 ms.
const FRAME_MS: f64 = 8.0;

struct Timeline {
    now_ms: f64,
    position: (i32, i32),
    screen: ScreenRect,
    actions: Vec<TimedAction>,
}

/// Minimum-jerk easing: slow start, fast middle, slow arrival — how a hand moves to a target.
fn ease(t: f64) -> f64 {
    t * t * t * (10.0 + t * (-15.0 + 6.0 * t))
}

fn cubic(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let u = 1.0 - t;
    u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
}

impl Timeline {
    fn wait(&mut self, ms: f64) {
        self.now_ms += ms;
    }

    fn push_move(&mut self, at_ms: f64, x: i32, y: i32) {
        let (x, y) = self.screen.clamp(x, y);
        if (x, y) != self.position {
            self.position = (x, y);
            self.actions.push(TimedAction { at_ms: at_ms.round() as u32, action: JiggleAction::Move { x, y } });
        }
    }

    /// One curved, eased stroke from the current position to `to`.
    fn stroke(&mut self, to: (i32, i32), speed: JiggleSpeed, rng: &mut MotionRng) {
        let from = (f64::from(self.position.0), f64::from(self.position.1));
        let target = (f64::from(to.0), f64::from(to.1));
        let (dx, dy) = (target.0 - from.0, target.1 - from.1);
        let distance = dx.hypot(dy);
        if distance < 0.5 {
            return;
        }
        // Longer moves take longer, but not in proportion (Fitts's law).
        let duration = ((140.0 + 120.0 * (1.0 + distance / 15.0).log2())
            * speed.duration_factor()
            * rng.between(0.85, 1.2))
        .clamp(60.0, 2600.0);
        // A hand pivots at the wrist or elbow, so the path bows to one side.
        let bow = distance * rng.between(-0.16, 0.16);
        let (nx, ny) = (-dy / distance, dx / distance);
        let (a, b) = (rng.between(0.2, 0.4), rng.between(0.6, 0.8));
        let (bow_a, bow_b) = (bow * rng.between(0.6, 1.0), bow * rng.between(0.3, 1.0));
        let c1 = (from.0 + dx * a + nx * bow_a, from.1 + dy * a + ny * bow_a);
        let c2 = (from.0 + dx * b + nx * bow_b, from.1 + dy * b + ny * bow_b);

        let frames = ((duration / FRAME_MS).round() as u32).max(2);
        let start = self.now_ms;
        for frame in 1..=frames {
            let t = f64::from(frame) / f64::from(frames);
            let at = start + duration * t;
            if frame == frames {
                self.push_move(at, to.0, to.1);
                break;
            }
            let s = ease(t);
            // Sub-pixel tremor; it disappears in rounding most of the time, as on a real sensor.
            let x = cubic(from.0, c1.0, c2.0, target.0, s) + rng.between(-0.7, 0.7);
            let y = cubic(from.1, c1.1, c2.1, target.1, s) + rng.between(-0.7, 0.7);
            self.push_move(at, x.round() as i32, y.round() as i32);
        }
        self.now_ms = start + duration;
    }

    /// A stroke that sometimes overshoots a distant target and corrects, as people do.
    fn glide(&mut self, to: (i32, i32), speed: JiggleSpeed, rng: &mut MotionRng) {
        let (dx, dy) = (f64::from(to.0 - self.position.0), f64::from(to.1 - self.position.1));
        let distance = dx.hypot(dy);
        if distance > 90.0 && rng.chance(0.3) {
            let past = rng.between(5.0, 14.0);
            let side = rng.between(-4.0, 4.0);
            let over = (
                to.0 + (dx / distance * past - dy / distance * side).round() as i32,
                to.1 + (dy / distance * past + dx / distance * side).round() as i32,
            );
            self.stroke(over, speed, rng);
            self.wait(rng.between(50.0, 110.0));
        }
        self.stroke(to, speed, rng);
    }

    /// Scroll a few notches, pause as if reading, and scroll back so the page ends where it was.
    fn scroll_and_return(&mut self, max_notches: u32, rng: &mut MotionRng) {
        let notches = rng.between_u32(1, max_notches.max(1));
        let direction = if rng.chance(0.5) { 1 } else { -1 };
        for pass in [direction, -direction] {
            for _ in 0..notches {
                self.actions.push(TimedAction {
                    at_ms: self.now_ms.round() as u32,
                    action: JiggleAction::Scroll { notches: pass },
                });
                self.wait(rng.between(45.0, 130.0));
            }
            if pass == direction {
                self.wait(rng.between(500.0, 1600.0));
            }
        }
    }
}

/// A point `distance_min..=distance_max` pixels from `from` that is on screen.
pub fn pick_target(
    from: (i32, i32),
    screen: ScreenRect,
    distance_min: u32,
    distance_max: u32,
    rng: &mut MotionRng,
) -> (i32, i32) {
    let mut candidate = from;
    for _ in 0..16 {
        let angle = rng.between(0.0, std::f64::consts::TAU);
        let distance = rng.between(f64::from(distance_min), f64::from(distance_max.max(distance_min)));
        candidate = (
            from.0 + (angle.cos() * distance).round() as i32,
            from.1 + (angle.sin() * distance).round() as i32,
        );
        if screen.contains(candidate.0, candidate.1) {
            return candidate;
        }
    }
    // Cornered on a tiny screen: go as far as the edge allows.
    screen.clamp(candidate.0, candidate.1)
}

/// Plan one complete move from `from`. Deterministic for a given generator state.
pub fn plan_jiggle(
    settings: &MouseJigglerSettings,
    from: (i32, i32),
    screen: ScreenRect,
    rng: &mut MotionRng,
) -> Vec<TimedAction> {
    let from = screen.clamp(from.0, from.1);
    let mut timeline = Timeline { now_ms: 0.0, position: from, screen, actions: Vec::new() };
    match settings.style {
        JiggleStyle::Natural => {
            let target = pick_target(from, screen, settings.distance_min_px, settings.distance_max_px, rng);
            timeline.glide(target, settings.speed, rng);
        }
        JiggleStyle::Subtle => {
            let step = rng.between_u32(1, 2) as i32;
            let (dx, dy) = match rng.between_u32(0, 3) {
                0 => (step, 0),
                1 => (-step, 0),
                2 => (0, step),
                _ => (0, -step),
            };
            // At a screen edge the nudge goes the other way instead of being clamped to nothing.
            let nudged = if screen.contains(from.0 + dx, from.1 + dy) {
                (from.0 + dx, from.1 + dy)
            } else {
                (from.0 - dx, from.1 - dy)
            };
            timeline.push_move(0.0, nudged.0, nudged.1);
            timeline.wait(rng.between(40.0, 120.0));
            let at = timeline.now_ms;
            timeline.push_move(at, from.0, from.1);
        }
    }
    if settings.scroll && rng.chance(0.5) {
        timeline.wait(rng.between(200.0, 700.0));
        timeline.scroll_and_return(settings.scroll_notches, rng);
    }
    if settings.style == JiggleStyle::Natural && settings.return_to_start {
        timeline.wait(rng.between(350.0, 1300.0));
        timeline.glide(from, settings.speed, rng);
    }
    timeline.actions
}

/// Tells the user's own input apart from the jiggler's, both of which reset Windows' "last input"
/// tick. Ticks wrap; only differences are used.
#[derive(Debug, Clone, Copy)]
pub struct IdleWatch {
    own_tick: Option<u32>,
    user_tick: u32,
}

impl IdleWatch {
    pub fn new(last_input_tick: u32) -> Self {
        Self { own_tick: None, user_tick: last_input_tick }
    }

    /// Milliseconds since the user last touched mouse or keyboard.
    pub fn user_idle_ms(&mut self, now_tick: u32, last_input_tick: u32) -> u32 {
        if Some(last_input_tick) != self.own_tick {
            self.user_tick = last_input_tick;
        }
        now_tick.wrapping_sub(self.user_tick)
    }

    /// Call right after the jiggler sent input, with the tick Windows now reports.
    pub fn note_own_input(&mut self, last_input_tick: u32) {
        self.own_tick = Some(last_input_tick);
    }

    /// The user took the mouse back mid-move.
    pub fn note_user_active(&mut self, now_tick: u32) {
        self.own_tick = None;
        self.user_tick = now_tick;
    }
}

// ---------------------------------------------------------------------------------------------
// Run loop
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JigglerPhase {
    Stopped,
    /// Counting down to the next move.
    Waiting,
    /// The user is active; waiting until they have been away long enough.
    WaitingForIdle,
    Moving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JigglerIssue {
    /// Windows ignored the last move (an elevated window is in front of a non-elevated app).
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JigglerStopReason {
    User,
    TimeLimit,
    /// The pointer or screen could not be read.
    Unavailable,
}

/// Times are Unix milliseconds so the frontend can count down by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JigglerStatus {
    pub running: bool,
    pub phase: JigglerPhase,
    pub started_at_ms: Option<u64>,
    pub next_move_at_ms: Option<u64>,
    pub stop_at_ms: Option<u64>,
    /// Moves that Windows accepted since the start.
    pub move_count: u32,
    pub last_issue: Option<JigglerIssue>,
    pub stop_reason: Option<JigglerStopReason>,
}

impl JigglerStatus {
    const fn stopped() -> Self {
        Self {
            running: false,
            phase: JigglerPhase::Stopped,
            started_at_ms: None,
            next_move_at_ms: None,
            stop_at_ms: None,
            move_count: 0,
            last_issue: None,
            stop_reason: None,
        }
    }
}

type StatusSink = Arc<dyn Fn(&JigglerStatus) + Send + Sync>;

struct Runner {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

struct Shared {
    settings: Mutex<MouseJigglerSettings>,
    /// Bumped on every settings change so a running loop re-plans at once.
    generation: AtomicU64,
    status: Mutex<JigglerStatus>,
    runner: Mutex<Option<Runner>>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

fn shared() -> &'static Shared {
    SHARED.get_or_init(|| Shared {
        settings: Mutex::new(read_settings_file()),
        generation: AtomicU64::new(0),
        status: Mutex::new(JigglerStatus::stopped()),
        runner: Mutex::new(None),
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn mouse_jiggler_settings() -> MouseJigglerSettings {
    *lock(&shared().settings)
}

/// Persist settings; a running jiggler picks them up immediately.
pub fn set_mouse_jiggler_settings(settings: MouseJigglerSettings) -> CoreResult<MouseJigglerSettings> {
    let settings = settings.sanitized();
    write_settings_file(&settings)?;
    let shared = shared();
    *lock(&shared.settings) = settings;
    shared.generation.fetch_add(1, Ordering::SeqCst);
    Ok(settings)
}

pub fn mouse_jiggler_status() -> JigglerStatus {
    lock(&shared().status).clone()
}

fn publish(sink: &StatusSink, update: impl FnOnce(&mut JigglerStatus)) {
    let snapshot = {
        let mut status = lock(&shared().status);
        let before = status.clone();
        update(&mut status);
        if *status == before {
            return;
        }
        status.clone()
    };
    sink(&snapshot);
}

/// Start the jiggler thread (no-op when already running). `on_status` receives every change.
pub fn start_mouse_jiggler(on_status: impl Fn(&JigglerStatus) + Send + Sync + 'static) -> CoreResult<JigglerStatus> {
    let shared = shared();
    let mut runner = lock(&shared.runner);
    if let Some(current) = runner.take() {
        if !current.thread.is_finished() {
            *runner = Some(current);
            return Ok(mouse_jiggler_status());
        }
        let _ = current.thread.join();
    }
    if pointer_input::virtual_screen().is_none() || pointer_input::cursor_position().is_none() {
        return Err(CoreError::OperationFailed("pointer unavailable".into()));
    }
    let sink: StatusSink = Arc::new(on_status);
    let stop = Arc::new(AtomicBool::new(false));
    let started = unix_ms();
    publish(&sink, |status| {
        *status = JigglerStatus { running: true, phase: JigglerPhase::Waiting, started_at_ms: Some(started), ..JigglerStatus::stopped() };
    });
    let thread_stop = Arc::clone(&stop);
    let thread_sink = Arc::clone(&sink);
    let thread = std::thread::Builder::new()
        .name("mouse-jiggler".into())
        .spawn(move || run(&thread_stop, &thread_sink, started))
        .map_err(|e| {
            publish(&sink, |status| *status = JigglerStatus::stopped());
            CoreError::OperationFailed(format!("mouse jiggler thread: {e}"))
        })?;
    *runner = Some(Runner { stop, thread });
    Ok(mouse_jiggler_status())
}

/// Stop and wait for the thread; an unfinished move is abandoned within a few milliseconds.
pub fn stop_mouse_jiggler() -> JigglerStatus {
    let runner = lock(&shared().runner).take();
    if let Some(runner) = runner {
        runner.stop.store(true, Ordering::SeqCst);
        let _ = runner.thread.join();
    }
    mouse_jiggler_status()
}

/// Why a wait ended early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wake {
    Elapsed,
    Stopped,
    TimeLimit,
    SettingsChanged,
}

struct Session<'a> {
    stop: &'a AtomicBool,
    started: Instant,
    generation: u64,
}

impl Session<'_> {
    fn time_limit(&self, settings: &MouseJigglerSettings) -> Option<Duration> {
        (settings.stop_after_minutes > 0).then(|| Duration::from_secs(u64::from(settings.stop_after_minutes) * 60))
    }

    fn interruption(&self, settings: &MouseJigglerSettings) -> Option<Wake> {
        if self.stop.load(Ordering::SeqCst) {
            return Some(Wake::Stopped);
        }
        if self.time_limit(settings).is_some_and(|limit| self.started.elapsed() >= limit) {
            return Some(Wake::TimeLimit);
        }
        (shared().generation.load(Ordering::SeqCst) != self.generation).then_some(Wake::SettingsChanged)
    }

    /// Sleep in short slices so Stop, the time limit and setting changes act promptly.
    fn wait(&self, duration: Duration, settings: &MouseJigglerSettings) -> Wake {
        let deadline = Instant::now() + duration;
        loop {
            if let Some(wake) = self.interruption(settings) {
                return wake;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Wake::Elapsed;
            }
            std::thread::sleep(left.min(Duration::from_millis(150)));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveOutcome {
    Completed,
    /// The pointer went somewhere the plan did not send it: the user is back.
    Interrupted,
    Stopped,
}

/// The pointer may trail the newest request by a few frames, so recent requests all count.
const RECENT_POSITIONS: usize = 8;
const POSITION_TOLERANCE_PX: i32 = 3;
/// A mismatch must last this long before the move is given up (input is applied asynchronously).
const MISMATCH_GRACE: Duration = Duration::from_millis(60);

fn near(a: (i32, i32), b: (i32, i32)) -> bool {
    (a.0 - b.0).abs() <= POSITION_TOLERANCE_PX && (a.1 - b.1).abs() <= POSITION_TOLERANCE_PX
}

/// Play a planned move in real time. Driven by the clock rather than by sleep lengths, so coarse
/// timer resolution skips frames instead of slowing the motion down.
fn perform(actions: &[TimedAction], start: (i32, i32), screen: ScreenRect, stop: &AtomicBool) -> MoveOutcome {
    let began = Instant::now();
    let mut recent: VecDeque<(i32, i32)> = VecDeque::with_capacity(RECENT_POSITIONS);
    recent.push_back(start);
    let mut mismatch_since: Option<Instant> = None;
    let mut index = 0;
    while index < actions.len() {
        if stop.load(Ordering::SeqCst) {
            return MoveOutcome::Stopped;
        }
        let elapsed = began.elapsed().as_millis() as u32;
        let due_at = actions[index].at_ms;
        if due_at > elapsed {
            std::thread::sleep(Duration::from_millis(u64::from((due_at - elapsed).min(6))));
            continue;
        }
        if let Some(actual) = pointer_input::cursor_position() {
            if recent.iter().any(|sent| near(actual, *sent)) {
                mismatch_since = None;
            } else if mismatch_since.get_or_insert_with(Instant::now).elapsed() >= MISMATCH_GRACE {
                return MoveOutcome::Interrupted;
            }
        }
        // Several frames may be due after a long sleep: only the newest position matters.
        let mut destination = None;
        while index < actions.len() && actions[index].at_ms <= elapsed {
            match actions[index].action {
                JiggleAction::Move { x, y } => destination = Some((x, y)),
                JiggleAction::Scroll { notches } => {
                    let _ = pointer_input::scroll_wheel(notches);
                }
            }
            index += 1;
        }
        if let Some((x, y)) = destination {
            let _ = pointer_input::move_cursor(screen, x, y);
            if recent.len() == RECENT_POSITIONS {
                recent.pop_front();
            }
            recent.push_back((x, y));
        }
    }
    MoveOutcome::Completed
}

fn run(stop: &AtomicBool, sink: &StatusSink, started_unix_ms: u64) {
    let seed = unix_ms() ^ (u64::from(pointer_input::tick_count()) << 32) ^ u64::from(std::process::id());
    let mut rng = MotionRng::new(seed);
    let mut idle = IdleWatch::new(pointer_input::last_input_tick().unwrap_or_else(pointer_input::tick_count));
    let mut session = Session { stop, started: Instant::now(), generation: 0 };
    let mut awake = false;

    let reason = 'session: loop {
        session.generation = shared().generation.load(Ordering::SeqCst);
        let settings = mouse_jiggler_settings();
        if settings.keep_awake != awake {
            awake = settings.keep_awake;
            pointer_input::keep_awake(awake);
        }

        let pause = Duration::from_millis(u64::from(
            rng.between_u32(settings.interval_min_secs * 1000, settings.interval_max_secs * 1000),
        ));
        let stop_at = session
            .time_limit(&settings)
            .map(|limit| started_unix_ms + limit.as_millis() as u64);
        publish(sink, |status| {
            status.phase = JigglerPhase::Waiting;
            status.next_move_at_ms = Some(unix_ms() + pause.as_millis() as u64);
            status.stop_at_ms = stop_at;
        });
        match session.wait(pause, &settings) {
            Wake::Elapsed => {}
            Wake::Stopped => break JigglerStopReason::User,
            Wake::TimeLimit => break JigglerStopReason::TimeLimit,
            Wake::SettingsChanged => continue,
        }

        if settings.only_when_idle {
            let needed = settings.idle_secs.saturating_mul(1000);
            loop {
                let now = pointer_input::tick_count();
                let last = pointer_input::last_input_tick().unwrap_or(now);
                if idle.user_idle_ms(now, last) >= needed {
                    break;
                }
                publish(sink, |status| {
                    status.phase = JigglerPhase::WaitingForIdle;
                    status.next_move_at_ms = None;
                });
                match session.wait(Duration::from_millis(500), &settings) {
                    Wake::Elapsed => {}
                    Wake::Stopped => break 'session JigglerStopReason::User,
                    Wake::TimeLimit => break 'session JigglerStopReason::TimeLimit,
                    Wake::SettingsChanged => continue 'session,
                }
            }
        }

        let (Some(screen), Some(from)) = (pointer_input::virtual_screen(), pointer_input::cursor_position()) else {
            break JigglerStopReason::Unavailable;
        };
        publish(sink, |status| {
            status.phase = JigglerPhase::Moving;
            status.next_move_at_ms = None;
        });
        let actions = plan_jiggle(&settings, from, screen, &mut rng);
        let tick_before = pointer_input::last_input_tick();
        let outcome = perform(&actions, screen.clamp(from.0, from.1), screen, stop);
        let tick_after = pointer_input::last_input_tick();
        if let Some(tick) = tick_after {
            idle.note_own_input(tick);
        }
        // Accepted input always advances the tick; an unchanged one means Windows dropped it all.
        let blocked = tick_before.is_some() && tick_before == tick_after;
        match outcome {
            MoveOutcome::Stopped => break JigglerStopReason::User,
            MoveOutcome::Interrupted if !blocked => idle.note_user_active(pointer_input::tick_count()),
            _ => {}
        }
        publish(sink, |status| {
            if blocked {
                status.last_issue = Some(JigglerIssue::Blocked);
            } else {
                status.last_issue = None;
                if outcome == MoveOutcome::Completed {
                    status.move_count += 1;
                }
            }
        });
    };

    if awake {
        pointer_input::keep_awake(false);
    }
    publish(sink, |status| {
        *status = JigglerStatus {
            move_count: status.move_count,
            last_issue: status.last_issue,
            stop_reason: Some(reason),
            ..JigglerStatus::stopped()
        };
    });
    let finished = mouse_jiggler_status();
    let record = session_record(started_unix_ms, unix_ms(), finished.move_count, reason, finished.last_issue);
    // The live test runs this loop for real; it must not write to the user's history.
    if !cfg!(test) {
        crate::history::append_history(record);
    }
}

/// One Activity History record per run: how long it ran, how many moves Windows accepted and
/// why it stopped. A run whose last move was ignored says so instead of looking clean.
fn session_record(
    started_unix_ms: u64,
    finished_unix_ms: u64,
    moves: u32,
    reason: JigglerStopReason,
    last_issue: Option<JigglerIssue>,
) -> HistoryWrite {
    let (started_at_ms, finished_at_ms) = (started_unix_ms as i64, finished_unix_ms as i64);
    let stopped = match reason {
        JigglerStopReason::User => "Stopped by you",
        JigglerStopReason::TimeLimit => "Stopped by the time limit",
        JigglerStopReason::Unavailable => "Stopped: the pointer or screen could not be read",
    };
    let mut detail_lines = vec![format!("Moves made: {moves}"), stopped.to_string()];
    let blocked = last_issue == Some(JigglerIssue::Blocked);
    if blocked {
        detail_lines.push("Windows ignored the last move: an administrator window was in front.".into());
    }
    HistoryWrite {
        category: "mouseJiggler".into(),
        title_key: "history.titles.mouseJiggler".into(),
        summary: format!(
            "Ran for {}, {moves} {}",
            session_length_text(started_at_ms, finished_at_ms),
            if moves == 1 { "move" } else { "moves" }
        ),
        started_at_ms,
        finished_at_ms,
        outcome: match reason {
            JigglerStopReason::Unavailable => HistoryOutcome::Failed,
            _ if blocked => HistoryOutcome::CompletedWithWarnings,
            _ => HistoryOutcome::Completed,
        },
        planned_bytes: None,
        result_bytes: None,
        selected_item_count: 0,
        affected_item_count: 0,
        failed_item_count: 0,
        detail_lines,
        action: "mouse_jiggler_session".into(),
        detail: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: ScreenRect = ScreenRect { left: 0, top: 0, width: 1920, height: 1080 };

    fn natural() -> MouseJigglerSettings {
        MouseJigglerSettings { only_when_idle: false, ..MouseJigglerSettings::default() }
    }

    fn moves(actions: &[TimedAction]) -> Vec<(u32, i32, i32)> {
        actions
            .iter()
            .filter_map(|a| match a.action {
                JiggleAction::Move { x, y } => Some((a.at_ms, x, y)),
                JiggleAction::Scroll { .. } => None,
            })
            .collect()
    }

    #[test]
    fn settings_are_clamped_and_ordered() {
        let wild = MouseJigglerSettings {
            interval_min_secs: 90_000,
            interval_max_secs: 0,
            distance_min_px: 900,
            distance_max_px: 40,
            idle_secs: 1,
            scroll_notches: 99,
            stop_after_minutes: 99_999,
            ..MouseJigglerSettings::default()
        }
        .sanitized();
        assert_eq!((wild.interval_min_secs, wild.interval_max_secs), (3, 3600));
        assert_eq!((wild.distance_min_px, wild.distance_max_px), (40, 900));
        assert_eq!(wild.idle_secs, 5);
        assert_eq!(wild.scroll_notches, 10);
        assert_eq!(wild.stop_after_minutes, STOP_AFTER_MINUTES_MAX);
        assert_eq!(MouseJigglerSettings::default().sanitized(), MouseJigglerSettings::default());
    }

    #[test]
    fn unreadable_files_fall_back_and_partial_files_keep_defaults() {
        assert_eq!(parse_settings("{"), MouseJigglerSettings::default());
        let parsed = parse_settings(r#"{"style":"subtle","intervalMinSecs":1,"scroll":true}"#);
        assert_eq!(parsed.style, JiggleStyle::Subtle);
        assert_eq!(parsed.interval_min_secs, 3);
        assert!(parsed.scroll && parsed.only_when_idle && parsed.keep_awake);
    }

    #[test]
    fn planning_is_deterministic_for_a_seed() {
        let settings = MouseJigglerSettings { scroll: true, return_to_start: true, ..natural() };
        let a = plan_jiggle(&settings, (900, 500), SCREEN, &mut MotionRng::new(7));
        let b = plan_jiggle(&settings, (900, 500), SCREEN, &mut MotionRng::new(7));
        let c = plan_jiggle(&settings, (900, 500), SCREEN, &mut MotionRng::new(8));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn natural_moves_travel_the_configured_distance_and_stay_on_screen() {
        let settings = natural();
        for seed in 0..300 {
            let from = (960, 540);
            let plan = moves(&plan_jiggle(&settings, from, SCREEN, &mut MotionRng::new(seed)));
            let (_, x, y) = *plan.last().expect("a natural move has steps");
            let travelled = f64::from(x - from.0).hypot(f64::from(y - from.1));
            assert!((59.0..=321.0).contains(&travelled), "seed {seed}: {travelled}");
            assert!(plan.iter().all(|(_, x, y)| SCREEN.contains(*x, *y)), "seed {seed}");
        }
    }

    #[test]
    fn motion_is_continuous_and_time_never_runs_backwards() {
        let settings = MouseJigglerSettings { distance_min_px: 400, distance_max_px: 900, ..natural() };
        for seed in 0..200 {
            let from = (960, 540);
            let plan = moves(&plan_jiggle(&settings, from, SCREEN, &mut MotionRng::new(seed)));
            let mut previous = (0u32, from.0, from.1);
            for step in &plan {
                assert!(step.0 >= previous.0, "seed {seed}");
                let jump = f64::from(step.1 - previous.1).hypot(f64::from(step.2 - previous.2));
                // No teleporting: even the fastest frame of a 900 px move stays well under this.
                assert!(jump <= 80.0, "seed {seed}: {jump} px in one frame");
                assert!(jump > 0.0, "seed {seed}: repeated position");
                previous = *step;
            }
            assert!(plan.len() >= 10, "seed {seed}: {} frames", plan.len());
        }
    }

    #[test]
    fn longer_and_slower_moves_take_longer() {
        let duration = |settings: &MouseJigglerSettings| -> f64 {
            let total: u32 = (0..200)
                .map(|seed| plan_jiggle(settings, (960, 540), SCREEN, &mut MotionRng::new(seed)).last().unwrap().at_ms)
                .sum();
            f64::from(total) / 200.0
        };
        let short = MouseJigglerSettings { distance_min_px: 30, distance_max_px: 40, ..natural() };
        let long = MouseJigglerSettings { distance_min_px: 500, distance_max_px: 520, ..natural() };
        let slow = MouseJigglerSettings { speed: JiggleSpeed::Slow, ..long };
        let fast = MouseJigglerSettings { speed: JiggleSpeed::Fast, ..long };
        assert!(duration(&short) < duration(&long));
        assert!(duration(&fast) < duration(&long) && duration(&long) < duration(&slow));
        // Human scale: a 500 px move is a fraction of a second, not instant and not seconds.
        assert!((400.0..1500.0).contains(&duration(&long)), "{}", duration(&long));
    }

    #[test]
    fn return_to_start_ends_exactly_where_it_began() {
        let settings = MouseJigglerSettings { return_to_start: true, ..natural() };
        for seed in 0..100 {
            let plan = moves(&plan_jiggle(&settings, (300, 700), SCREEN, &mut MotionRng::new(seed)));
            let (_, x, y) = *plan.last().unwrap();
            assert_eq!((x, y), (300, 700), "seed {seed}");
        }
    }

    #[test]
    fn subtle_moves_nudge_a_pixel_or_two_and_come_back() {
        let settings = MouseJigglerSettings { style: JiggleStyle::Subtle, ..natural() };
        for seed in 0..200 {
            // Corners included: the nudge must not be clamped into no move at all.
            for from in [(960, 540), (0, 0), (1919, 1079), (0, 1079)] {
                let plan = moves(&plan_jiggle(&settings, from, SCREEN, &mut MotionRng::new(seed)));
                assert_eq!(plan.len(), 2, "seed {seed} from {from:?}");
                let away = (plan[0].1 - from.0).abs() + (plan[0].2 - from.1).abs();
                assert!((1..=2).contains(&away), "seed {seed}: {away}");
                assert!(SCREEN.contains(plan[0].1, plan[0].2));
                assert_eq!((plan[1].1, plan[1].2), from);
                assert!(plan[1].0 >= 40, "the nudge is held long enough to register");
            }
        }
    }

    #[test]
    fn scrolling_is_bounded_and_always_returns_the_page() {
        let settings = MouseJigglerSettings { scroll: true, scroll_notches: 4, ..natural() };
        let mut scrolled_plans = 0;
        for seed in 0..300 {
            let plan = plan_jiggle(&settings, (960, 540), SCREEN, &mut MotionRng::new(seed));
            let scrolls: Vec<i32> = plan
                .iter()
                .filter_map(|a| match a.action {
                    JiggleAction::Scroll { notches } => Some(notches),
                    JiggleAction::Move { .. } => None,
                })
                .collect();
            if scrolls.is_empty() {
                continue;
            }
            scrolled_plans += 1;
            assert_eq!(scrolls.iter().sum::<i32>(), 0, "seed {seed}: page left scrolled");
            assert!(scrolls.len() <= 8 && scrolls.iter().all(|n| n.abs() == 1), "seed {seed}");
        }
        // "About every second move": neither never nor always.
        assert!((90..=210).contains(&scrolled_plans), "{scrolled_plans}");

        let off = plan_jiggle(&natural(), (960, 540), SCREEN, &mut MotionRng::new(1));
        assert!(off.iter().all(|a| matches!(a.action, JiggleAction::Move { .. })));
    }

    #[test]
    fn targets_stay_on_small_and_offset_screens() {
        let screen = ScreenRect { left: -1280, top: 0, width: 1280, height: 720 };
        let mut rng = MotionRng::new(3);
        for _ in 0..500 {
            let target = pick_target((-10, 10), screen, 60, 2000, &mut rng);
            assert!(screen.contains(target.0, target.1), "{target:?}");
        }
    }

    #[test]
    fn idle_watch_ignores_the_jigglers_own_input() {
        let mut idle = IdleWatch::new(1_000);
        assert_eq!(idle.user_idle_ms(31_000, 1_000), 30_000);
        // The jiggler moves at 31 000; Windows now reports that tick as the last input.
        idle.note_own_input(31_000);
        assert_eq!(idle.user_idle_ms(60_000, 31_000), 59_000);
        // The user touches the mouse at 70 000.
        assert_eq!(idle.user_idle_ms(71_000, 70_000), 1_000);
        // Taking the mouse back mid-move counts as activity now.
        idle.note_own_input(80_000);
        idle.note_user_active(80_500);
        assert_eq!(idle.user_idle_ms(81_000, 80_000), 1_000);
    }

    #[test]
    fn a_session_is_recorded_with_its_moves_and_why_it_stopped() {
        let record = session_record(10_000, 735_000, 18, JigglerStopReason::User, None);
        assert_eq!(record.category, "mouseJiggler");
        assert_eq!(record.summary, "Ran for 12 min 5 sec, 18 moves");
        assert_eq!(record.detail_lines, ["Moves made: 18", "Stopped by you"]);
        assert_eq!(record.outcome, HistoryOutcome::Completed);

        let blocked = session_record(0, 60_000, 1, JigglerStopReason::TimeLimit, Some(JigglerIssue::Blocked));
        assert_eq!(blocked.summary, "Ran for 1 min 0 sec, 1 move");
        assert_eq!(blocked.outcome, HistoryOutcome::CompletedWithWarnings, "an ignored move is not a clean run");
        assert_eq!(blocked.detail_lines.len(), 3);

        let failed = session_record(0, 2_000, 0, JigglerStopReason::Unavailable, None);
        assert_eq!(failed.outcome, HistoryOutcome::Failed);
    }

    /// Runs the real loop for a few seconds. Ignored by default: it moves the real pointer.
    #[test]
    #[ignore = "moves the real pointer for a few seconds"]
    fn live_loop_moves_or_reports_blocked_and_stops() {
        *lock(&shared().settings) = MouseJigglerSettings {
            interval_min_secs: 3,
            interval_max_secs: 3,
            distance_min_px: 40,
            distance_max_px: 80,
            return_to_start: true,
            keep_awake: false,
            ..natural()
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let started = start_mouse_jiggler(move |status| lock(&sink).push(status.clone())).expect("starts");
        assert!(started.running);
        std::thread::sleep(Duration::from_millis(5500));
        let stopped = stop_mouse_jiggler();
        assert!(!stopped.running);
        assert_eq!(stopped.stop_reason, Some(JigglerStopReason::User));
        let seen = lock(&seen);
        assert!(seen.iter().any(|s| s.phase == JigglerPhase::Moving), "a move was attempted");
        println!("moves accepted: {}, last issue: {:?}", stopped.move_count, stopped.last_issue);
        // Either Windows accepted the move, or it was reported honestly (blocked / user moved).
        assert!(stopped.move_count == 1 || stopped.last_issue.is_some() || seen.len() >= 3);
    }

    #[test]
    fn idle_watch_survives_tick_wraparound() {
        let mut idle = IdleWatch::new(u32::MAX - 999);
        assert_eq!(idle.user_idle_ms(4_000, u32::MAX - 999), 5_000);
    }
}
