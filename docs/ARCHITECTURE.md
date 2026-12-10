# herd — Architecture

## Overview

herd is a macOS and Windows CLI that moves visible windows to a single display. A platform-independent core (display selection, layouts, snapshots, reporting) sits on top of one native backend per OS, selected at compile time.

## System Architecture

```
┌───────────────────────────────────────────────────┐
│                    CLI Layer                      │
│  main.rs → clap parsing → platform::init → dispatch│
├───────────────────────────────────────────────────┤
│                 Orchestration                     │
│  herd.rs → target selection, layouts              │
│            (cascade / fill / zoom), reporting     │
├──────────────────┬────────────────────────────────┤
│  monitor.rs      │  window.rs                     │
│  Rect, ordering, │  WindowInfo, cascade and       │
│  DisplayTarget   │  fill math                     │
├──────────────────┴────────────────────────────────┤
│  snapshot.rs → save/restore frames to JSON        │
├───────────────────────────────────────────────────┤
│  platform/ (one compiled per target OS)           │
│  macos.rs   AXUIElement, NSScreen, NSWorkspace,   │
│             CGDisplayIsBuiltin                    │
│  windows.rs EnumDisplayMonitors, EnumWindows,     │
│             SetWindowPos, DwmGetWindowAttribute   │
└───────────────────────────────────────────────────┘
```

### Platform contract

Each backend in `src/platform/` exposes the same items (documented in `platform/mod.rs`):

| Item                         | Purpose                                                               |
| ---------------------------- | --------------------------------------------------------------------- |
| `WindowHandle`               | Opaque handle (`HWND` as `isize`, or a retained `AXUIElement`)        |
| `init()`                     | DPI awareness (Windows) / Accessibility permission check (macOS)      |
| `enumerate_monitors()`       | Displays with frame, work area, primary and built-in flags            |
| `enumerate_windows(monitors)` | Herdable windows plus skipped windows with reasons                    |
| `set_frame(w, x, y, size)`   | Move, optionally resize                                               |
| `window_frame(w)`            | Read the current frame                                                |
| `zoom_window(w)`             | Native zoom; `Ok(false)` when unavailable                             |
| `find_window(snapshot)`      | Re-locate a snapshotted window for undo, validating identity         |

All rects use global top-left-origin coordinates (y grows down). The macOS backend converts AppKit's bottom-left-origin frames using the first screen's height (the menu-bar screen, not `NSScreen.mainScreen`).

## Data Flow

### Herd Operation

```
1. platform::init (DPI awareness / Accessibility check)
2. Enumerate monitors → sort primary-first, index → find target
3. Enumerate windows → apply platform filters
4. Pick windows: cascade = those not on target; fill/zoom = all
5. Save snapshot (pre-herd frames)
6. Arrange:
   cascade  move only, 30px diagonal offset
   fill     move + resize to work area minus margins
   zoom     move + shrink, trigger native zoom on all windows,
            wait once (400 ms), verify each, fall back to fill
7. Report results
```

### Undo Operation

```
1. Read most recent snapshot
2. For each saved window, platform::find_window validates identity:
   Windows: HWND + title match
   macOS:   pid + CGWindowID
3. Restore original position and size
4. Delete consumed snapshot
```

## Window Filtering Pipeline

### macOS

```
Running apps (NSWorkspace)
  ├─ Not a regular (Dock) app, or hidden? ── skip app
  ├─ AXWindows unavailable? ──────────────── skip app (reported if unexpected)
  └─ For each window:
       ├─ Subrole ≠ AXStandardWindow? ──── skip (dialogs, panels, sheets)
       ├─ AXMinimized? ─────────────────── skip
       ├─ AXFullScreen? ────────────────── skip
       └─ ✓ Herdable window
```

Each AX call has a 1 s messaging timeout so an unresponsive app can't hang herd.

### Windows

```
All top-level windows (EnumWindows)
  │
  ├─ IsWindowVisible? ──── NO ──→ skip
  │
  ├─ IsIconic? ─────────── YES ─→ skip (minimized)
  │
  ├─ WS_EX_TOOLWINDOW? ── YES ─→ skip (floating toolbars)
  │
  ├─ WS_EX_NOACTIVATE? ── YES ─→ skip (non-interactive)
  │
  ├─ DWMWA_CLOAKED? ────── YES ─→ skip (hidden UWP)
  │
  ├─ Empty title? ──────── YES ─→ skip (system invisible)
  │
  ├─ Shell class? ──────── YES ─→ skip (Progman, WorkerW,
  │                                  Shell_TrayWnd, etc.)
  │
  ├─ Already on target? ── YES ─→ skip (no-op)
  │
  └─ ✓ Herdable window
```

### Filtered Window Classes

The following Win32 window classes are explicitly skipped:

| Class                                 | Description                  |
| ------------------------------------- | ---------------------------- |
| `Progman`                             | Desktop / Program Manager    |
| `WorkerW`                             | Desktop background worker    |
| `Shell_TrayWnd`                       | Taskbar (primary)            |
| `Shell_SecondaryTrayWnd`              | Taskbar (secondary monitors) |
| `Windows.UI.Core.CoreWindow`          | UWP core window              |
| `XamlExplorerHostIslandWindow`        | XAML host island             |
| `TopLevelWindowForOverflowXamlIsland` | XAML overflow island         |

## Cascade Positioning

```
Monitor work area (excludes taskbar):
┌─────────────────────────────────────┐
│ ┌─────────────┐                     │
│ │  Window 1   │                     │
│ │  ┌─────────────┐                  │
│ │  │  Window 2   │                  │
│ │  │  ┌─────────────┐               │
│ └──│  │  Window 3   │               │
│    │  │             │               │
│    └──│             │               │
│       └─────────────┘               │
│                                     │
└─────────────────────────────────────┘

Offset: 30px horizontal, 30px vertical per window
Wrap: when next position would place >50% of window outside work area
Wrap offset: each wrap cycle shifts start position by 15px to prevent stacking
```

## Native Zoom (macOS)

`--layout zoom` performs `AXZoomWindow` on the window's green button. Before zooming, the window is shrunk to 60% of the fill frame so the zoom can't toggle an already-zoomed window back to a smaller size. After the settle delay, a zoom is accepted only if the size changed and the window is still on the target display; otherwise the window is resized to the fill frame. Windows the app refuses to resize fully are reported as "app constrained size".

## Snapshot Format

```json
{
  "version": 1,
  "timestamp": "2026-03-25T16:30:00Z",
  "target_display": 1,
  "windows": [
    {
      "hwnd": 12345678,
      "title": "Visual Studio Code",
      "rect": { "left": 100, "top": 50, "right": 1380, "bottom": 818 },
      "monitor_index": 2,
      "pid": 4242,
      "app": "Code"
    }
  ]
}
```

`hwnd` holds the platform window id (`HWND` on Windows, `CGWindowID` on macOS). `pid` and `app` default to `0`/`""` when loading older snapshots.

**Storage**: `{data_local_dir}/herd/snapshots/{unix_timestamp_ms}.json` — `~/Library/Application Support` on macOS, `%LOCALAPPDATA%` on Windows

**Retention**: Max 10 snapshots (FIFO pruning after each save)

**Undo safety**:

- Window identity is validated before restoring (HWND + title on Windows, pid + CGWindowID on macOS)
- Snapshot is only deleted after restore attempt completes (allows retry on partial failure)
- Both position and size are restored (important for mixed-DPI setups)

## DPI Handling (Windows)

The app sets per-monitor DPI awareness v2 at startup via `SetProcessDpiAwarenessContext`. This ensures:

- Window coordinates are in physical pixels, not scaled
- Moving windows between monitors with different DPI works correctly
- No coordinate translation needed between monitors
- Undo correctly restores original dimensions after DPI-induced resize

If the DPI awareness call fails (e.g., already set by a manifest), a warning is logged and the tool continues with potentially virtualized coordinates.

## Error Handling Strategy

| Scenario                | Behavior                                                        |
| ----------------------- | --------------------------------------------------------------- |
| Single monitor          | Print friendly message (cascade layout only)                    |
| No built-in display     | Print message suggesting `herd list`                            |
| No Accessibility access | macOS shows the system prompt; herd explains how to allow it    |
| No herdable windows     | Print "All windows are already on Display N", exit 0            |
| Invalid display number  | Print available displays, exit 1                                |
| Can't move admin window | Warn per-window, continue with others, suggest running as admin |
| Move/resize fails       | Report per window, continue with remaining windows              |
| No snapshot for undo    | Print "No previous herd operation to undo", exit 0              |
| HWND reused (undo)      | Skip window with warning, continue with others                  |
| Window closed (undo)    | Skip window with warning, continue with others                  |
