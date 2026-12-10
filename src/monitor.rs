use std::fmt;
use std::str::FromStr;

use log::debug;

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    /// Platform display handle (`HMONITOR` on Windows, `CGDirectDisplayID` on macOS).
    pub handle: isize,
    pub index: u32,
    pub device_name: String,
    pub rect: Rect,
    /// Usable area, excluding the taskbar / menu bar and Dock.
    pub work_area: Rect,
    pub is_primary: bool,
    pub is_builtin: bool,
}

/// Screen rectangle in global, top-left-origin coordinates (y grows downward).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    #[cfg_attr(windows, allow(dead_code))] // Windows uses MonitorFromWindow instead
    pub fn overlap_area(&self, other: &Rect) -> i64 {
        let w = self.right.min(other.right) - self.left.max(other.left);
        let h = self.bottom.min(other.bottom) - self.top.max(other.top);
        if w <= 0 || h <= 0 {
            0
        } else {
            w as i64 * h as i64
        }
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} @ ({},{})",
            self.width(),
            self.height(),
            self.left,
            self.top
        )
    }
}

/// Which display to herd windows onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayTarget {
    Primary,
    Builtin,
    Index(u32),
}

impl FromStr for DisplayTarget {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "primary" | "main" => Ok(Self::Primary),
            "builtin" | "built-in" | "internal" => Ok(Self::Builtin),
            n => n
                .parse::<u32>()
                .ok()
                .filter(|&i| i > 0)
                .map(Self::Index)
                .ok_or_else(|| {
                    format!("expected a display number, \"primary\" or \"builtin\", got \"{s}\"")
                }),
        }
    }
}

impl fmt::Display for DisplayTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Primary => write!(f, "primary"),
            Self::Builtin => write!(f, "builtin"),
            Self::Index(n) => write!(f, "{n}"),
        }
    }
}

/// Sort monitors primary-first, then left-to-right/top-to-bottom, and assign 1-based indices.
pub fn sort_and_index(monitors: &mut [MonitorInfo]) {
    monitors.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then(a.rect.left.cmp(&b.rect.left))
            .then(a.rect.top.cmp(&b.rect.top))
    });

    for (i, m) in monitors.iter_mut().enumerate() {
        m.index = (i + 1) as u32;
    }

    debug!("Found {} monitors", monitors.len());
    for m in monitors.iter() {
        debug!(
            "  Display {}: {} {} work={}{}{}",
            m.index,
            m.device_name,
            m.rect,
            m.work_area,
            if m.is_primary { " (Primary)" } else { "" },
            if m.is_builtin { " (Built-in)" } else { "" }
        );
    }
}

pub fn find_target_monitor(
    monitors: &[MonitorInfo],
    target: Option<DisplayTarget>,
) -> Option<&MonitorInfo> {
    match target.unwrap_or(DisplayTarget::Primary) {
        DisplayTarget::Primary => monitors.iter().find(|m| m.is_primary),
        DisplayTarget::Builtin => monitors.iter().find(|m| m.is_builtin),
        DisplayTarget::Index(n) => monitors.iter().find(|m| m.index == n),
    }
}

/// The monitor a window rect overlaps most, falling back to the nearest by center distance.
#[cfg_attr(windows, allow(dead_code))] // Windows uses MonitorFromWindow instead
pub fn monitor_for_rect<'a>(monitors: &'a [MonitorInfo], rect: &Rect) -> Option<&'a MonitorInfo> {
    let best = monitors
        .iter()
        .map(|m| (m, m.rect.overlap_area(rect)))
        .max_by_key(|&(_, area)| area)?;
    if best.1 > 0 {
        return Some(best.0);
    }
    let (cx, cy) = (
        (rect.left as i64 + rect.right as i64) / 2,
        (rect.top as i64 + rect.bottom as i64) / 2,
    );
    monitors.iter().min_by_key(|m| {
        let mx = (m.rect.left as i64 + m.rect.right as i64) / 2;
        let my = (m.rect.top as i64 + m.rect.bottom as i64) / 2;
        (mx - cx).pow(2) + (my - cy).pow(2)
    })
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

    fn monitor(handle: isize, r: Rect, is_primary: bool, is_builtin: bool) -> MonitorInfo {
        MonitorInfo {
            handle,
            index: 0,
            device_name: format!("DISPLAY{handle}"),
            rect: r,
            work_area: r,
            is_primary,
            is_builtin,
        }
    }

    fn two_monitors() -> Vec<MonitorInfo> {
        let mut monitors = vec![
            monitor(2, rect(1920, 0, 3840, 1080), false, true),
            monitor(1, rect(0, 0, 1920, 1080), true, false),
        ];
        sort_and_index(&mut monitors);
        monitors
    }

    #[test]
    fn test_rect_dimensions() {
        let r = rect(100, 50, 1380, 818);
        assert_eq!(r.width(), 1280);
        assert_eq!(r.height(), 768);
    }

    #[test]
    fn test_rect_display() {
        assert_eq!(format!("{}", rect(0, 0, 1920, 1080)), "1920x1080 @ (0,0)");
    }

    #[test]
    fn test_sort_and_index_primary_first() {
        let monitors = two_monitors();
        assert_eq!(monitors[0].handle, 1);
        assert_eq!(monitors[0].index, 1);
        assert_eq!(monitors[1].index, 2);
    }

    #[test]
    fn test_find_target_primary() {
        let monitors = two_monitors();
        let target = find_target_monitor(&monitors, None).unwrap();
        assert!(target.is_primary);
        assert_eq!(target.index, 1);
    }

    #[test]
    fn test_find_target_by_index() {
        let monitors = two_monitors();
        let target = find_target_monitor(&monitors, Some(DisplayTarget::Index(2))).unwrap();
        assert_eq!(target.index, 2);
        assert!(!target.is_primary);
    }

    #[test]
    fn test_find_target_builtin() {
        let monitors = two_monitors();
        let target = find_target_monitor(&monitors, Some(DisplayTarget::Builtin)).unwrap();
        assert!(target.is_builtin);
        assert!(find_target_monitor(&monitors[..1], Some(DisplayTarget::Builtin)).is_none());
    }

    #[test]
    fn test_display_target_parse() {
        assert_eq!("2".parse(), Ok(DisplayTarget::Index(2)));
        assert_eq!("Built-in".parse(), Ok(DisplayTarget::Builtin));
        assert_eq!("primary".parse(), Ok(DisplayTarget::Primary));
        assert!("0".parse::<DisplayTarget>().is_err());
        assert!("left".parse::<DisplayTarget>().is_err());
    }

    #[test]
    fn test_monitor_for_rect_largest_overlap() {
        let monitors = two_monitors();
        // Mostly on the right display
        let m = monitor_for_rect(&monitors, &rect(1800, 100, 2600, 700)).unwrap();
        assert_eq!(m.handle, 2);
    }

    #[test]
    fn test_monitor_for_rect_offscreen_uses_nearest() {
        let monitors = two_monitors();
        let m = monitor_for_rect(&monitors, &rect(5000, 0, 5400, 300)).unwrap();
        assert_eq!(m.handle, 2);
    }
}
