# Copilot Instructions for herd

## What is herd?

A Rust CLI for macOS and Windows that moves visible application windows onto a single display. It calls native APIs directly: Win32 via the `windows` crate, and the Accessibility API / AppKit via the `objc2-*` crates. This is **not** a general window manager — it solves one problem well. macOS is the current focus; Windows parity items are tracked in `ROADMAP.md`.

## Build, Test, Lint

```sh
cargo build                       # Debug build
cargo build --release             # Release build
cargo test                        # All tests
cargo test test_cascade_basic     # Single test by name
cargo test -- --nocapture         # Tests with stdout
cargo clippy                      # Lint
cargo fmt -- --check              # Format check
cargo fmt                         # Auto-format
cargo run -- list                 # Run a command directly
cargo run -- --dry-run            # Preview herd without moving windows
RUST_LOG=debug cargo run -- list  # Verbose debug logging
```

All four checks must pass before committing: `cargo build && cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt -- --check`

## Architecture

**Data flow for `herd` (default command):**
platform init → enumerate monitors → sort/index → select target → enumerate/filter windows → save snapshot → arrange (cascade/fill/zoom) → report

**Module responsibilities:**

- `main.rs` — Entry point. Inits `env_logger`, parses CLI, calls `platform::init()` (DPI awareness on Windows, Accessibility check on macOS; skipped for `version`), dispatches to `herd::run`, `herd::list_displays`, `herd::undo`, or `version::print_version`.
- `cli.rs` — Clap derive definitions. `Cli` (`--display <N|primary|builtin>`, `--layout cascade|fill|zoom`, `--dry-run`, `--verbose`) and `Commands` (`List`, `Undo`, `Version`).
- `herd.rs` — Orchestration and layouts. Cascade moves only windows not on the target; fill/zoom act on all windows. Zoom triggers native zoom on every window, waits once, verifies, and falls back to fill.
- `monitor.rs` — Portable `MonitorInfo`, `Rect` (global top-left coords), `DisplayTarget`. Sorts primary-first then left-to-right/top-to-bottom with 1-based indices; `monitor_for_rect` picks by largest overlap.
- `window.rs` — Portable `WindowInfo` (`id`, `pid`, `app`, `title`, `rect`, `monitor_handle`, platform `handle`), `Layout`, `cascade_positions` (30px diagonal, 15px wrap shift), `fill_frame`, `unzoom_size`.
- `snapshot.rs` — Saves JSON to `{data_local_dir}/herd/snapshots/{timestamp_millis}.json`. Max 10, FIFO pruning. `hwnd` field holds the platform window id; `pid`/`app` are `#[serde(default)]`.
- `platform/mod.rs` — Documents the backend contract; `#[cfg]`-selects one backend. `platform/windows.rs` (Win32) and `platform/macos.rs` (AXUIElement, NSScreen, NSWorkspace, private `_AXUIElementGetWindow` for CGWindowID).
- `error.rs` — `HerdError` enum (`SingleMonitor`, `InvalidDisplay`, `NoBuiltinDisplay`, `NoWindowsToMove`, `NoSnapshot`).
- `scripts/macos/` — `launcher.applescript` builds `herd.app` (owns Accessibility permission, runs the CLI). `move-and-zoom.applescript` is a legacy prototype.

## Git Policy

- **Never commit automatically.** Do not run `git commit`, `git push`, or any
  other command that creates or modifies commits without explicit user approval.
- Always present proposed changes and let the user decide when to commit.
- This applies to all agents, sub-agents, and automated workflows.

## Key Conventions

### Error Handling
- Use `anyhow::Result` for all command functions. Orchestration errors are printed as friendly messages and return `Ok(())`; only truly unexpected failures bubble up.
- Per-window failures during herd/undo are logged as warnings and skipped — the operation continues.

### Logging
- Use `log::debug!` / `log::info!` / `log::warn!` for diagnostics — **never `println!`** except for intentional user-facing output.
- Enable with `RUST_LOG=debug`.

### Platform Rules
- Core modules (`herd`, `monitor`, `window`, `snapshot`) must stay platform-independent; all OS calls live in `src/platform/`.
- Every backend must expose the same items listed in `platform/mod.rs`. Type-check the other OS with `cargo clippy --target x86_64-pc-windows-msvc --all-targets` (or `aarch64-apple-darwin`).
- macOS: treat every AX call as fallible, keep the AX messaging timeout, only touch `AXStandardWindow`s, and convert AppKit frames using the first screen's height (not `mainScreen`).

### Win32 API Rules
- All Win32 calls go in `unsafe` blocks with safety comments when non-obvious.
- Always check return values from Win32 APIs (`BOOL`, `Result`).
- `HWND` handles are stored as `isize` and converted only at the Win32 call site.
- Window handles can become invalid at any time — validate before use.
- Use `SWP_NOSIZE` for herd (preserve size), restore both position and size for undo.
- Filter defensively: better to skip an unusual window than crash or move a system window.

### Adding a New Command
1. Add variant to `Commands` in `src/cli.rs`
2. Add handler function in `src/herd.rs`
3. Add `match` arm in `src/main.rs`
4. Update `README.md` and `CHANGELOG.md`

### Adding a New Window Filter
1. Add the check to `enumerate_windows` in the relevant `src/platform/*.rs` (Windows: `EnumWindows` callback + class blacklist)
2. On macOS, record a `(label, reason)` in `WindowScan::skipped`
3. Document in `docs/ARCHITECTURE.md`

### Commit Messages
Follow [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `docs:`, `test:`, etc.

### Testing Limitations
Unit tests cover portable logic (cascade/fill math, display selection, snapshot serialization). Actual window movement can only be tested manually; CI builds and tests on both macOS and Windows.

### Platform
macOS and Windows. Requires Rust 1.85+. Platform crates are target-specific dependencies in `Cargo.toml` (`windows` with Win32 feature gates; `objc2-*` with minimal features).
