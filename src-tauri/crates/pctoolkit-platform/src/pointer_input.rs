//! Synthetic pointer input and user-idle facts for the Mouse Jiggler.
//!
//! Movement and scrolling go through `SendInput`, the same path a real mouse takes, so Windows
//! resets its idle timers. Every event carries [`OWN_INPUT_TAG`] so the Input Lock hook can let
//! the app's own movement through. Windows still marks the events as injected; software that
//! looks for that flag can tell them from a physical mouse, and nothing here tries to hide it.

use crate::{PlatformError, PlatformResult};

/// `dwExtraInfo` value on every event this module sends ("PCTK").
pub const OWN_INPUT_TAG: usize = 0x5043_544B;

/// Bounding rectangle of all monitors, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl ScreenRect {
    pub fn right(&self) -> i32 {
        self.left + self.width - 1
    }
    pub fn bottom(&self) -> i32 {
        self.top + self.height - 1
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x <= self.right() && y >= self.top && y <= self.bottom()
    }
    pub fn clamp(&self, x: i32, y: i32) -> (i32, i32) {
        (x.clamp(self.left, self.right()), y.clamp(self.top, self.bottom()))
    }
}

/// `SendInput` absolute coordinate (0..=65535 across `extent` pixels) that lands on `pixel`.
/// Aims at the middle of the pixel's band so rounding inside Windows cannot shift it.
pub fn absolute_coordinate(pixel: i32, origin: i32, extent: i32) -> i32 {
    if extent <= 0 {
        return 0;
    }
    let offset = i64::from((pixel - origin).clamp(0, extent - 1));
    (((2 * offset + 1) * 65536) / (2 * i64::from(extent))).clamp(0, 65535) as i32
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetLastInputInfo, SendInput, INPUT, INPUT_0, INPUT_MOUSE, LASTINPUTINFO, MOUSEEVENTF_ABSOLUTE,
        MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    /// One notch of a standard wheel.
    const WHEEL_DELTA: i32 = 120;

    pub fn virtual_screen() -> Option<ScreenRect> {
        let rect = unsafe {
            ScreenRect {
                left: GetSystemMetrics(SM_XVIRTUALSCREEN),
                top: GetSystemMetrics(SM_YVIRTUALSCREEN),
                width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
                height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
            }
        };
        (rect.width > 0 && rect.height > 0).then_some(rect)
    }

    pub fn cursor_position() -> Option<(i32, i32)> {
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point) }.ok().map(|_| (point.x, point.y))
    }

    fn send(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> PlatformResult<()> {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    // Wheel deltas are signed; the field is declared unsigned.
                    mouseData: data as u32,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: OWN_INPUT_TAG,
                },
            },
        };
        let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        if sent == 1 {
            Ok(())
        } else {
            // Zero means another program or UIPI blocked the injection.
            Err(PlatformError::OperationFailed("pointer input was blocked".into()))
        }
    }

    pub fn move_cursor(screen: ScreenRect, x: i32, y: i32) -> PlatformResult<()> {
        send(
            absolute_coordinate(x, screen.left, screen.width),
            absolute_coordinate(y, screen.top, screen.height),
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    }

    pub fn scroll_wheel(notches: i32) -> PlatformResult<()> {
        send(0, 0, notches.saturating_mul(WHEEL_DELTA), MOUSEEVENTF_WHEEL)
    }

    pub fn last_input_tick() -> Option<u32> {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        unsafe { GetLastInputInfo(&mut info) }.as_bool().then_some(info.dwTime)
    }

    pub fn tick_count() -> u32 {
        unsafe { GetTickCount() }
    }

    /// Holds the display and system awake until the calling thread ends or passes `false`.
    pub fn keep_awake(on: bool) {
        let state = if on {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        unsafe { SetThreadExecutionState(state) };
    }
}

#[cfg(windows)]
pub use windows_impl::{
    cursor_position, keep_awake, last_input_tick, move_cursor, scroll_wheel, tick_count, virtual_screen,
};

#[cfg(not(windows))]
mod unsupported {
    use super::*;

    pub fn virtual_screen() -> Option<ScreenRect> {
        None
    }
    pub fn cursor_position() -> Option<(i32, i32)> {
        None
    }
    pub fn move_cursor(_screen: ScreenRect, _x: i32, _y: i32) -> PlatformResult<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn scroll_wheel(_notches: i32) -> PlatformResult<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn last_input_tick() -> Option<u32> {
        None
    }
    pub fn tick_count() -> u32 {
        0
    }
    pub fn keep_awake(_on: bool) {}
}

#[cfg(not(windows))]
pub use unsupported::{
    cursor_position, keep_awake, last_input_tick, move_cursor, scroll_wheel, tick_count, virtual_screen,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_coordinates_cover_the_whole_range() {
        assert_eq!(absolute_coordinate(0, 0, 1920), 17);
        assert_eq!(absolute_coordinate(1919, 0, 1920), 65518);
        // Left of the origin and past the far edge clamp to the edge pixels.
        assert_eq!(absolute_coordinate(-50, 0, 1920), absolute_coordinate(0, 0, 1920));
        assert_eq!(absolute_coordinate(5000, 0, 1920), absolute_coordinate(1919, 0, 1920));
        assert_eq!(absolute_coordinate(10, 0, 0), 0);
    }

    #[test]
    fn absolute_coordinates_map_back_to_the_same_pixel() {
        // Windows maps a normalized value back with `value * extent / 65536`.
        for extent in [1280, 1920, 2560, 3840, 5760] {
            for pixel in [0, 1, 7, extent / 3, extent / 2, extent - 2, extent - 1] {
                let value = i64::from(absolute_coordinate(pixel, 0, extent));
                assert_eq!((value * i64::from(extent) / 65536) as i32, pixel, "{pixel} of {extent}");
            }
        }
    }

    #[test]
    fn negative_origins_of_a_left_hand_monitor_are_handled() {
        let screen = ScreenRect { left: -1920, top: 0, width: 3840, height: 1080 };
        assert!(screen.contains(-1920, 0) && screen.contains(1919, 1079));
        assert!(!screen.contains(1920, 0) && !screen.contains(0, 1080));
        assert_eq!(screen.clamp(-5000, 5000), (-1920, 1079));
        assert_eq!(absolute_coordinate(-1920, screen.left, screen.width), 8);
    }
}

/// Moves the real pointer a short way and back. Ignored by default; run it by hand after changing
/// the injection code. It cannot pass while an elevated window is in the foreground (Windows drops
/// injected input there) or while someone is moving the mouse.
#[cfg(all(test, windows))]
mod live_tests {
    use super::*;
    use std::time::Duration;

    fn settled_position() -> (i32, i32) {
        std::thread::sleep(Duration::from_millis(30));
        cursor_position().expect("cursor position")
    }

    /// One round trip; `true` when both moves landed exactly and counted as input.
    fn round_trip(screen: ScreenRect) -> bool {
        let start = cursor_position().expect("cursor position");
        let before = last_input_tick().expect("last input");
        std::thread::sleep(Duration::from_millis(40));
        let target = screen.clamp(start.0 + 37, start.1 + 23);
        let target = if target == start { screen.clamp(start.0 - 37, start.1 - 23) } else { target };
        move_cursor(screen, target.0, target.1).expect("move");
        let landed = settled_position() == target && last_input_tick() != Some(before);
        move_cursor(screen, start.0, start.1).expect("move back");
        landed && settled_position() == start
    }

    #[test]
    #[ignore = "moves the real pointer for a moment"]
    fn moves_land_on_the_requested_pixel_and_count_as_input() {
        let screen = virtual_screen().expect("virtual screen");
        let landed = (0..5).any(|_| {
            let landed = round_trip(screen);
            if !landed {
                std::thread::sleep(Duration::from_millis(400));
            }
            landed
        });
        assert!(landed, "no injected move landed (elevated window in front, or the mouse is in use)");
    }
}
