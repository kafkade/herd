use clap::ValueEnum;

use crate::monitor::{MonitorInfo, Rect};
use crate::platform::WindowHandle;

#[derive(Debug, Clone)]
pub struct WindowInfo {
    /// Platform window id (`HWND` on Windows, `CGWindowID` on macOS). Persisted in snapshots.
    pub id: isize,
    /// Owning process id (0 when unknown).
    pub pid: i32,
    pub app: String,
    pub title: String,
    pub rect: Rect,
    pub monitor_handle: isize,
    pub handle: WindowHandle,
}

impl WindowInfo {
    pub fn monitor_index(&self, monitors: &[MonitorInfo]) -> Option<u32> {
        monitors
            .iter()
            .find(|m| m.handle == self.monitor_handle)
            .map(|m| m.index)
    }

    /// Human-readable "App — Title" label for reports.
    pub fn label(&self) -> String {
        label(&self.app, &self.title)
    }
}

pub fn label(app: &str, title: &str) -> String {
    match (app.is_empty(), title.is_empty()) {
        (true, _) => format!("\"{title}\""),
        (false, true) => format!("{app} — (untitled)"),
        (false, false) => format!("{app} — {title}"),
    }
}

/// How windows are arranged on the target display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Layout {
    /// Diagonal cascade, preserving window sizes
    Cascade,
    /// Resize each window to fill the display's usable area
    Fill,
    /// Native zoom (macOS green button), falling back to fill
    Zoom,
}

pub fn windows_on_monitor<'a>(
    windows: &'a [WindowInfo],
    monitor: &MonitorInfo,
) -> Vec<&'a WindowInfo> {
    windows
        .iter()
        .filter(|w| w.monitor_handle == monitor.handle)
        .collect()
}

pub fn windows_not_on_monitor<'a>(
    windows: &'a [WindowInfo],
    monitor: &MonitorInfo,
) -> Vec<&'a WindowInfo> {
    windows
        .iter()
        .filter(|w| w.monitor_handle != monitor.handle)
        .collect()
}

/// Calculate cascade positions for windows on a target monitor.
/// Returns Vec of (x, y) positions. Window sizes are preserved.
pub fn cascade_positions(
    count: usize,
    work_area: &Rect,
    window_sizes: &[(i32, i32)],
) -> Vec<(i32, i32)> {
    const OFFSET: i32 = 30;
    let inset = OFFSET;

    let mut positions = Vec::with_capacity(count);
    let mut x = work_area.left + inset;
    let mut y = work_area.top + inset;
    let mut wrap_count: i32 = 0;

    for (i, &(w, h)) in window_sizes.iter().enumerate().take(count) {
        // Wrap if window would be >50% outside work area
        if x + w / 2 > work_area.right || y + h / 2 > work_area.bottom {
            wrap_count += 1;
            // Offset each wrap so windows don't stack exactly on top of each other
            x = work_area.left + inset + (wrap_count * OFFSET / 2);
            y = work_area.top + inset + (wrap_count * OFFSET / 2);
        }

        positions.push((x, y));

        if i < count - 1 {
            x += OFFSET;
            y += OFFSET;
        }
    }

    positions
}

const FILL_MARGIN_X: i32 = 20;
const FILL_MARGIN_TOP: i32 = 40;
const FILL_MARGIN_BOTTOM: i32 = 20;

/// The frame a window gets in `fill` layout (and the zoom fallback): the work area minus margins.
pub fn fill_frame(work_area: &Rect) -> Rect {
    Rect {
        left: work_area.left + FILL_MARGIN_X,
        top: work_area.top + FILL_MARGIN_TOP,
        right: work_area.right - FILL_MARGIN_X,
        bottom: work_area.bottom - FILL_MARGIN_BOTTOM,
    }
}

/// A size small enough to take a window out of its zoomed state before zooming it,
/// so the zoom action can't toggle it back to a previous smaller size.
pub fn unzoom_size(fill: &Rect) -> (i32, i32) {
    (fill.width() * 3 / 5, fill.height() * 3 / 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn test_cascade_basic() {
        let sizes = vec![(800, 600); 3];
        let positions = cascade_positions(3, &rect(0, 0, 1920, 1040), &sizes);
        assert_eq!(positions, vec![(30, 30), (60, 60), (90, 90)]);
    }

    #[test]
    fn test_cascade_wraps() {
        // 150x150 windows: the 5th at (150,150) would be >50% outside, so it wraps with a 15px shift.
        let sizes = vec![(150, 150); 5];
        let positions = cascade_positions(5, &rect(0, 0, 200, 200), &sizes);
        assert_eq!(positions[0], (30, 30));
        assert_eq!(positions[4], (45, 45));
    }

    #[test]
    fn test_cascade_empty() {
        assert!(cascade_positions(0, &rect(0, 0, 1920, 1080), &[]).is_empty());
    }

    #[test]
    fn test_fill_frame_on_offset_display() {
        // A display to the left of the primary, below a 25px menu bar
        let fill = fill_frame(&rect(-1512, 25, 0, 982));
        assert_eq!(fill, rect(-1492, 65, -20, 962));
        assert_eq!(unzoom_size(&fill), (883, 538));
    }

    #[test]
    fn test_label() {
        assert_eq!(label("Safari", "Apple"), "Safari — Apple");
        assert_eq!(label("Finder", ""), "Finder — (untitled)");
        assert_eq!(label("", "Notepad"), "\"Notepad\"");
    }
}
