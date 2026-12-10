//! Platform backends. Each backend exposes the same free functions and types:
//!
//! - `WindowHandle`: an opaque, cloneable handle used to manipulate a window.
//! - `SUPPORTS_ZOOM`: whether `zoom_window` can perform a native zoom.
//! - `init()`: process-wide setup (DPI awareness, permission checks).
//! - `enumerate_monitors()`: unsorted displays; the core sorts and indexes them.
//! - `enumerate_windows(monitors)`: herdable windows with `monitor_handle` assigned.
//! - `set_frame(window, x, y, size)`: move (and optionally resize) a window.
//! - `window_frame(window)`: read a window's current frame.
//! - `zoom_window(window)`: trigger a native zoom; `Ok(false)` when unavailable.
//! - `find_window(snapshot)`: re-locate a snapshotted window for undo, validating identity.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("herd supports only Windows and macOS");

/// Result of scanning for herdable windows.
#[derive(Debug, Default)]
pub struct WindowScan {
    pub windows: Vec<crate::window::WindowInfo>,
    /// Windows deliberately left alone, as `(label, reason)`.
    pub skipped: Vec<(String, String)>,
}
