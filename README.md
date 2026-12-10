# 🐑 herd

**Move all your windows to one display.** A fast, lightweight CLI for multi-monitor setups on macOS and Windows.

[![CI](https://github.com/kafkade/herd/actions/workflows/ci.yml/badge.svg)](https://github.com/kafkade/herd/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)
[![Landing Page](https://img.shields.io/badge/Web-kafkade.github.io%2Fherd-6ee7b7)](https://kafkade.github.io/herd)

## Why herd?

If you've ever:
- Unplugged a monitor and had windows scatter to weird positions
- Closed your laptop's external display and wanted everything back on the built-in screen
- Needed to quickly clear a screen for a presentation
- Just wanted all your windows in one place

**herd** rounds them up for you in one command.

## Quick Start

```sh
# Move all windows to the primary display
herd

# Move everything to the laptop screen and zoom each window to fit (macOS)
herd --display builtin --layout zoom

# See your displays and window counts
herd list

# Preview what would happen (no changes made)
herd --dry-run

# Move to a specific display
herd --display 2

# Undo — restore windows to their previous positions and sizes
herd undo
```

## Installation

### Build from Source

Requires [Rust](https://rustup.rs/) 1.85+:

```sh
git clone https://github.com/kafkade/herd.git
cd herd
cargo install --path .
```

### Windows binary

Download the latest `herd.exe` from [Releases](https://github.com/kafkade/herd/releases) and add it to your PATH.

### macOS permissions

herd uses the Accessibility API to move other apps' windows. On first run macOS asks you to allow the app that launched herd (your terminal) in **System Settings → Privacy & Security → Accessibility**.

For a one-key shortcut, build the small `herd.app` launcher described in [scripts/macos/README.md](scripts/macos/README.md). It owns the permission and can be bound to a hotkey with Shortcuts.

## Usage

### `herd` — Move windows to a display

```
$ herd
🐑 Herding windows to Display 1 (2560x1440 @ (0,0), Primary)...
✅ Herded 10 window(s) to Display 1.
```

### `herd --display <N|primary|builtin>` — Pick the target

`N` is a number from `herd list`. `builtin` is the laptop's internal screen (macOS only for now).

```
$ herd --display 2
🐑 Herding windows to Display 2 (2560x1440 @ (-2560,0))...
✅ Herded 9 window(s) to Display 2.
```

### `herd --layout <cascade|fill|zoom>` — Arrange windows

| Layout    | What it does                                                                                       |
| --------- | -------------------------------------------------------------------------------------------------- |
| `cascade` | Default. Moves windows from other displays in a diagonal cascade, keeping their sizes.             |
| `fill`    | Moves every window and resizes it to fill the display's usable area.                               |
| `zoom`    | Moves every window and applies the native zoom (the green button on macOS), falling back to `fill`. |

`fill` and `zoom` also rearrange windows already on the target display, so they work with a single display. On Windows, `zoom` currently behaves like `fill`.

```
$ herd --display builtin --layout zoom
🐑 Herding windows to Display 2 (1728x1117 @ (0,0), Built-in)...
  RESIZE Preview — scan.pdf (zoom had no effect): 1688×1037 — app constrained size
✅ Herded 12 window(s) to Display 2 (11 zoomed, 1 resized).
```

### `herd list` — Show displays and windows

```
$ herd list
Displays:
Display    Primary    Built-in   Resolution           Position             Windows
--------------------------------------------------------------------------------------
1          ✓                     2560x1440            (0, 0)               1
2                     ✓          1728x1117            (-1728, 323)         8

Total: 2 display(s), 9 window(s)
```

### `herd --dry-run` — Preview without moving

```
$ herd --dry-run
🐑 Herding windows to Display 1 (2560x1440 @ (0,0), Primary)...
  Would move Safari — Apple (Display 2 → Display 1)
  Would move Mail — Inbox (Display 2 → Display 1)
  ...
Dry run: 10 window(s) would be herded.
```

### `herd --verbose` — Per-window report

Prints one line per window (`MOVE`, `ZOOM`, `RESIZE`, `ERROR`) plus the windows herd deliberately skipped (`SKIP`) and why.

### `herd undo` — Restore previous positions

```
$ herd undo
🔄 Restoring 10 window(s)...
✅ Restored 10 window(s).
```

## CLI Reference

```
Usage: herd [OPTIONS] [COMMAND]

Commands:
  list     List displays and their windows
  undo     Restore windows to their previous positions
  version  Show version with animated logo

Options:
  -d, --display <N|primary|builtin>  Target display (default: primary)
  -l, --layout <LAYOUT>              cascade | fill | zoom (default: cascade)
  -n, --dry-run                      Show what would happen without moving windows
  -v, --verbose                      Print a line for every window, including skipped ones
  -h, --help                         Print help
  -V, --version                      Print version
```

## How It Works

1. **Enumerate displays** (`NSScreen` on macOS, `EnumDisplayMonitors` on Windows)
2. **Find the target** display (primary by default, or `--display`)
3. **Enumerate windows**, skipping ones that shouldn't move:
   - **macOS**: hidden apps, minimized and full-screen windows, and anything that isn't a standard window (dialogs, panels, popovers)
   - **Windows**: invisible, minimized, tool and cloaked (UWP) windows, and shell windows (taskbar, desktop)
4. **Save a snapshot** of current positions and sizes (for undo)
5. **Arrange** windows on the target display with the chosen layout
6. **Report** results

Snapshots are stored in your local data directory (`~/Library/Application Support/herd/snapshots` on macOS, `%LOCALAPPDATA%\herd\snapshots` on Windows). The last 10 are kept.

On Windows, herd is DPI-aware (Per-Monitor v2), so mixed-DPI setups are handled correctly.

## Architecture

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for details.

```
src/
├── main.rs            # Entry point, CLI dispatch
├── cli.rs             # Clap command definitions
├── herd.rs            # Orchestration (herd, list, undo) and layouts
├── monitor.rs         # Display types, ordering, target selection
├── window.rs          # Window type, cascade/fill math
├── snapshot.rs        # Position save/restore (JSON)
├── error.rs           # Error types
└── platform/
    ├── macos.rs       # Accessibility API + AppKit backend
    └── windows.rs     # Win32 backend
```

## Roadmap

See [ROADMAP.md](ROADMAP.md) for the full plan.

- [x] **v0.1.0** — Core CLI tool for Windows (herd, list, undo, dry-run)
- [ ] **v0.2.0** — macOS support, layouts, CI
- [ ] **v0.3.0** — macOS menu-bar app: hotkey, auto-herd on display disconnect
- [ ] **Later** — Windows parity (tray, hotkey, auto-herd), packaging

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for full guidelines.

1. Fork the repo
2. Create a feature branch (`git checkout -b feature/amazing-feature`)
3. Make your changes
4. Run checks: `cargo test && cargo clippy && cargo fmt -- --check`
5. Commit using [Conventional Commits](https://www.conventionalcommits.org/)
6. Open a Pull Request

## License

[MIT](LICENSE)

## Acknowledgments

- Built with [windows-rs](https://github.com/microsoft/windows-rs) and [objc2](https://github.com/madsmtm/objc2)
- CLI powered by [clap](https://github.com/clap-rs/clap)
