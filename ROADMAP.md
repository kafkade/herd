# herd — Roadmap

macOS is the current focus. Windows work is captured below and picked up once the macOS app ships.

## v0.1.0 — Core Working Tool (Windows) ✅

- [x] Project scaffolding (Cargo, deps, module structure)
- [x] Monitor enumeration (detect displays, primary, positions, DPI)
- [x] Window enumeration with filtering (visible, not minimized, not system, not cloaked)
- [x] Core herd operation (move windows to target with cascade)
- [x] CLI interface (clap derive: herd, list, undo, --display, --dry-run)
- [x] `herd list` command (display info + window counts)
- [x] Snapshot system (save before herd, restore on undo)
- [x] `--dry-run` flag (preview without moving)
- [x] DPI awareness (per-monitor v2)
- [x] Error handling (single monitor, no windows, invalid display, admin windows)
- [x] Unit tests (filtering logic, cascade math, snapshot serialization)
- [x] README.md (installation, usage, examples)

## v0.2.0 — macOS CLI

- [x] Platform split: shared core + `platform/{macos,windows}.rs` backends
- [x] Native macOS backend (Accessibility API + AppKit), ported from the AppleScript prototype
- [x] `--display builtin`
- [x] Layouts: `--layout cascade|fill|zoom`
- [x] `--verbose` per-window report
- [x] Undo on macOS (pid + CGWindowID identity)
- [x] GitHub Actions CI on macOS and Windows (build, test, clippy, fmt)
- [x] `herd.app` launcher (AppleScript) for hotkey use
- [ ] Release workflow: universal macOS binary + Windows `.exe` on tag
- [ ] Homebrew tap formula (`brew install kafkade/tap/herd`)
- [ ] Remove the legacy `move-and-zoom.applescript` after a few weeks of daily use

## v0.3.0 — macOS menu-bar app

Replaces the AppleScript launcher with a signed app that owns the Accessibility permission.

- [ ] Menu-bar agent (`LSUIElement`) with Herd / Undo / target and layout pickers
- [ ] Configurable global hotkey
- [ ] Auto-herd when a display disconnects (`CGDisplayRegisterReconfigurationCallback`)
- [ ] Launch at login (`SMAppService`)
- [ ] Config file (`~/Library/Application Support/herd/config.toml`) shared with the CLI
- [ ] Developer ID signing + notarization; Homebrew cask

## Later — Windows parity

Captured now, implemented after the macOS app.

- [ ] `--display builtin` (detect internal panels via DisplayConfig output technology)
- [ ] Native zoom (`ShowWindow(SW_MAXIMIZE)`) instead of the `fill` fallback
- [ ] `--verbose` skip reasons from the window filter
- [ ] System tray app with global hotkey
- [ ] Auto-herd on display disconnect (`WM_DISPLAYCHANGE`)
- [ ] winget manifest and Scoop bucket entry
- [ ] PowerShell tab completion

## Ideas

- [ ] `herd from <N>` — move windows from a specific display
- [ ] Named profiles (`herd save work`, `herd restore work`)
- [ ] `--json` output for `list`
- [ ] `--quiet` flag
- [ ] Raycast / Alfred extensions that call the CLI

## Non-Goals

- Not a general window manager (no tiling WM features)
- Not a virtual desktop / Spaces manager
- No always-on-top management
- No window snapping (the OS already has this)
- No Linux support for now
