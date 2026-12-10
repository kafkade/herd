use std::thread;
use std::time::Duration;

use anyhow::Result;
use log::{info, warn};

use crate::error::HerdError;
use crate::monitor::{self, DisplayTarget, MonitorInfo, Rect};
use crate::platform;
use crate::snapshot;
use crate::window::{self, Layout, WindowInfo};

/// Time for native zoom animations to settle before verifying the result.
const ZOOM_SETTLE: Duration = Duration::from_millis(400);

pub struct Options {
    pub display: Option<DisplayTarget>,
    pub layout: Layout,
    pub dry_run: bool,
    pub verbose: bool,
}

enum Outcome {
    Moved(i32, i32),
    Zoomed(Rect),
    Resized {
        reason: Option<String>,
        frame: Rect,
        requested: Rect,
    },
    Failed(String),
}

fn load_monitors() -> Result<Vec<MonitorInfo>> {
    let mut monitors = platform::enumerate_monitors()?;
    monitor::sort_and_index(&mut monitors);
    Ok(monitors)
}

pub fn run(opts: Options) -> Result<()> {
    let monitors = load_monitors()?;

    // Cascade only moves windows between displays; fill/zoom also rearrange a single display.
    if opts.layout == Layout::Cascade && monitors.len() < 2 {
        return Err(HerdError::SingleMonitor.into());
    }

    let target = monitor::find_target_monitor(&monitors, opts.display).ok_or_else(|| match opts
        .display
    {
        Some(DisplayTarget::Builtin) => HerdError::NoBuiltinDisplay,
        d => HerdError::InvalidDisplay(
            d.map(|d| d.to_string()).unwrap_or_default(),
            monitors.len() as u32,
        ),
    })?;

    println!(
        "🐑 Herding windows to Display {} ({}{}{})...",
        target.index,
        target.rect,
        if target.is_primary { ", Primary" } else { "" },
        if target.is_builtin { ", Built-in" } else { "" },
    );

    let scan = platform::enumerate_windows(&monitors)?;
    if opts.verbose {
        for (label, reason) in &scan.skipped {
            println!("  SKIP   {label}: {reason}");
        }
    }

    let to_move: Vec<&WindowInfo> = match opts.layout {
        Layout::Cascade => window::windows_not_on_monitor(&scan.windows, target),
        Layout::Fill | Layout::Zoom => scan.windows.iter().collect(),
    };

    if to_move.is_empty() {
        return Err(HerdError::NoWindowsToMove.into());
    }

    let from_display: Vec<u32> = to_move
        .iter()
        .map(|w| w.monitor_index(&monitors).unwrap_or(0))
        .collect();

    if opts.dry_run {
        let verb = match opts.layout {
            Layout::Cascade => "move",
            Layout::Fill => "move and fill",
            Layout::Zoom => "move and zoom",
        };
        for (w, from) in to_move.iter().zip(&from_display) {
            let route = if *from == target.index {
                format!("on Display {from}")
            } else {
                format!("Display {from} → Display {}", target.index)
            };
            println!("  Would {verb} {} ({route})", w.label());
        }
        println!("\nDry run: {} window(s) would be herded.", to_move.len());
        return Ok(());
    }

    let originals: Vec<WindowInfo> = to_move.iter().map(|w| (*w).clone()).collect();
    snapshot::save_snapshot(&originals, &from_display, target.index)?;

    let outcomes = match opts.layout {
        Layout::Cascade => cascade(&to_move, target),
        Layout::Fill => fill(&to_move, target),
        Layout::Zoom => zoom(&to_move, target),
    };

    report(&to_move, &outcomes, target, opts.verbose);
    Ok(())
}

fn cascade(windows: &[&WindowInfo], target: &MonitorInfo) -> Vec<Outcome> {
    let sizes: Vec<(i32, i32)> = windows
        .iter()
        .map(|w| (w.rect.width(), w.rect.height()))
        .collect();
    let positions = window::cascade_positions(windows.len(), &target.work_area, &sizes);

    windows
        .iter()
        .zip(positions)
        .map(|(w, (x, y))| match platform::set_frame(w, x, y, None) {
            Ok(()) => Outcome::Moved(x, y),
            Err(e) => Outcome::Failed(e.to_string()),
        })
        .collect()
}

fn fill_one(w: &WindowInfo, frame: &Rect, reason: Option<String>) -> Outcome {
    let size = (frame.width(), frame.height());
    match platform::set_frame(w, frame.left, frame.top, Some(size)) {
        Ok(()) => Outcome::Resized {
            reason,
            frame: platform::window_frame(w).unwrap_or(*frame),
            requested: *frame,
        },
        Err(e) => Outcome::Failed(match reason {
            Some(r) => format!("resize fallback failed ({r}) — {e}"),
            None => e.to_string(),
        }),
    }
}

fn fill(windows: &[&WindowInfo], target: &MonitorInfo) -> Vec<Outcome> {
    let frame = window::fill_frame(&target.work_area);
    windows.iter().map(|w| fill_one(w, &frame, None)).collect()
}

/// Native zoom with verification, falling back to fill. Zooms are triggered for all windows
/// first and verified after a single settle delay, so total time doesn't grow per window.
fn zoom(windows: &[&WindowInfo], target: &MonitorInfo) -> Vec<Outcome> {
    let frame = window::fill_frame(&target.work_area);
    if !platform::SUPPORTS_ZOOM {
        return windows.iter().map(|w| fill_one(w, &frame, None)).collect();
    }

    let mut outcomes: Vec<Option<Outcome>> = windows.iter().map(|_| None).collect();
    let mut fallback: Vec<(usize, String)> = Vec::new();
    let mut pending: Vec<(usize, Option<Rect>)> = Vec::new();

    for (i, w) in windows.iter().enumerate() {
        if let Err(e) = platform::set_frame(w, frame.left, frame.top, None) {
            outcomes[i] = Some(Outcome::Failed(e.to_string()));
            continue;
        }
        // Shrink first so the zoom can't toggle an already-zoomed window back to a smaller size.
        let _ = platform::set_frame(w, frame.left, frame.top, Some(window::unzoom_size(&frame)));
        let before = platform::window_frame(w).ok();
        match platform::zoom_window(w) {
            Ok(true) => pending.push((i, before)),
            Ok(false) => fallback.push((i, "zoom not offered".to_string())),
            Err(e) => fallback.push((i, format!("zoom failed — {e}"))),
        }
    }

    if !pending.is_empty() {
        thread::sleep(ZOOM_SETTLE);
    }

    for (i, before) in pending {
        match platform::window_frame(windows[i]) {
            Ok(after)
                if before.is_some_and(|b| {
                    (b.width(), b.height()) == (after.width(), after.height())
                }) =>
            {
                fallback.push((i, "zoom had no effect".to_string()))
            }
            Ok(after) if after.left < target.rect.left || after.left >= target.rect.right => {
                fallback.push((i, "zoom landed off the target display".to_string()))
            }
            Ok(after) => outcomes[i] = Some(Outcome::Zoomed(after)),
            Err(e) => fallback.push((i, e.to_string())),
        }
    }

    for (i, reason) in fallback {
        outcomes[i] = Some(fill_one(windows[i], &frame, Some(reason)));
    }

    outcomes
        .into_iter()
        .map(|o| o.unwrap_or_else(|| Outcome::Failed("not processed".to_string())))
        .collect()
}

fn report(windows: &[&WindowInfo], outcomes: &[Outcome], target: &MonitorInfo, verbose: bool) {
    let (mut moved, mut zoomed, mut resized, mut failed) = (0, 0, 0, 0);

    for (w, outcome) in windows.iter().zip(outcomes) {
        let label = w.label();
        let line = match outcome {
            Outcome::Moved(x, y) => {
                moved += 1;
                info!("Moved {label} to ({x}, {y})");
                verbose.then(|| format!("MOVE   {label} → ({x}, {y})"))
            }
            Outcome::Zoomed(f) => {
                zoomed += 1;
                info!("Zoomed {label} to {f}");
                verbose.then(|| format!("ZOOM   {label}: {}×{}", f.width(), f.height()))
            }
            Outcome::Resized {
                reason,
                frame,
                requested,
            } => {
                resized += 1;
                let constrained =
                    (frame.width(), frame.height()) != (requested.width(), requested.height());
                let reason = reason
                    .as_ref()
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default();
                let suffix = if constrained {
                    " — app constrained size"
                } else {
                    ""
                };
                info!("Resized {label}{reason} to {frame}");
                (verbose || constrained).then(|| {
                    format!(
                        "RESIZE {label}{reason}: {}×{}{suffix}",
                        frame.width(),
                        frame.height()
                    )
                })
            }
            Outcome::Failed(e) => {
                failed += 1;
                warn!("Could not move {label}: {e}");
                Some(format!("ERROR  {label}: {e}"))
            }
        };
        if let Some(line) = line {
            println!("  {line}");
        }
    }

    let herded = moved + zoomed + resized;
    let detail = match (zoomed, resized) {
        (0, 0) => String::new(),
        (0, r) => format!(" ({r} resized)"),
        (z, 0) => format!(" ({z} zoomed)"),
        (z, r) => format!(" ({z} zoomed, {r} resized)"),
    };
    println!(
        "✅ Herded {herded} window(s) to Display {}{detail}.",
        target.index
    );
    if failed > 0 {
        println!(
            "⚠️  {failed} window(s) could not be moved{}.",
            platform::MOVE_FAILURE_HINT
        );
    }
}

pub fn list_displays() -> Result<()> {
    let monitors = load_monitors()?;
    let windows = platform::enumerate_windows(&monitors)?.windows;

    println!("Displays:");
    println!(
        "{:<10} {:<10} {:<10} {:<20} {:<20} Windows",
        "Display", "Primary", "Built-in", "Resolution", "Position"
    );
    println!("{}", "-".repeat(86));

    for m in &monitors {
        let win_count = window::windows_on_monitor(&windows, m).len();
        println!(
            "{:<10} {:<10} {:<10} {:<20} {:<20} {}",
            m.index,
            if m.is_primary { "✓" } else { "" },
            if m.is_builtin { "✓" } else { "" },
            format!("{}x{}", m.rect.width(), m.rect.height()),
            format!("({}, {})", m.rect.left, m.rect.top),
            win_count,
        );
    }

    println!(
        "\nTotal: {} display(s), {} window(s)",
        monitors.len(),
        windows.len()
    );

    Ok(())
}

pub fn undo() -> Result<()> {
    let Some((snap, snapshot_path)) = snapshot::load_latest_snapshot()? else {
        return Err(HerdError::NoSnapshot.into());
    };

    println!(
        "🔄 Restoring {} window(s) from {}...",
        snap.windows.len(),
        snap.timestamp
    );

    let mut restored = 0;
    let mut skipped = 0;
    let mut failed = 0;

    for ws in &snap.windows {
        let w = match platform::find_window(ws) {
            Ok(w) => w,
            Err(reason) => {
                warn!("Skipping \"{}\": {reason}", ws.title);
                skipped += 1;
                continue;
            }
        };

        // Restore size too: zoom/fill change it, and it matters on mixed-DPI setups.
        let size = (ws.rect.width(), ws.rect.height());
        match platform::set_frame(&w, ws.rect.left, ws.rect.top, Some(size)) {
            Ok(()) => {
                info!("Restored {} to {}", w.label(), ws.rect);
                restored += 1;
            }
            Err(e) => {
                warn!("Could not restore {}: {e}", w.label());
                failed += 1;
            }
        }
    }

    println!("✅ Restored {} window(s).", restored);
    if skipped > 0 {
        println!(
            "⏭️  {} window(s) skipped (closed or no longer identifiable).",
            skipped
        );
    }
    if failed > 0 {
        println!(
            "⚠️  {} window(s) could not be restored (may have been closed).",
            failed
        );
    }

    // Only remove snapshot after the restore attempt
    if let Err(e) = snapshot::remove_snapshot(&snapshot_path) {
        warn!("Could not clean up snapshot: {}", e);
    }

    Ok(())
}
