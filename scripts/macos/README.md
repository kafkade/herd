# macOS helpers

## One-key herd with `herd.app`

macOS grants Accessibility permission to the app that *starts* a process. If a
hotkey runs `herd` directly, whichever app is frontmost gets asked for permission.
`launcher.applescript` builds a tiny `herd.app` that owns the permission and runs
`herd --display builtin --layout zoom`, showing the result as a notification.

1. Install the CLI (the launcher looks in `/opt/homebrew/bin`, `/usr/local/bin`
   and `~/.cargo/bin`):

   ```sh
   cargo install --path .
   ```

2. Build the app:

   ```sh
   osacompile -o ~/Applications/herd.app scripts/macos/launcher.applescript
   ```

3. Run `herd.app` once, then allow it in **System Settings → Privacy & Security →
   Accessibility**. Rebuilding the app resets this permission.

4. Bind a hotkey: in **Shortcuts**, create a shortcut with the **Open App →
   herd** action, then add a keyboard shortcut in its details.

To use another target or layout, edit `herdArgs` at the top of
`launcher.applescript` and rebuild.

## `move-and-zoom.applescript` (legacy)

The original prototype that the native `--layout zoom` was ported from. It needs
no build but is slower and has no `--dry-run` or `undo`. It will be removed once
the CLI has proven itself in daily use.
