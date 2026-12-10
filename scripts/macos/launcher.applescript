-- herd launcher: a tiny app that owns the Accessibility permission, so a hotkey
-- (e.g. a Shortcuts keyboard shortcut) doesn't make the frontmost app ask for it.
-- It runs the herd CLI; `herd` spawned from here inherits this app's permission.
--
-- Build:  osacompile -o ~/Applications/herd.app scripts/macos/launcher.applescript
-- See scripts/macos/README.md.

property herdArgs : "--display builtin --layout zoom"
property candidates : {"/opt/homebrew/bin/herd", "/usr/local/bin/herd", "~/.cargo/bin/herd"}

on findHerd()
	set home to POSIX path of (path to home folder)
	repeat with c in candidates
		set p to c as text
		if p starts with "~/" then set p to home & (text 3 thru -1 of p)
		try
			do shell script "test -x " & quoted form of p
			return p
		end try
	end repeat
	error "herd CLI not found. Install it with: cargo install --path <herd repo>"
end findHerd

on run
	try
		set herdPath to findHerd()
		set out to do shell script quoted form of herdPath & " " & herdArgs & " 2>&1"
		set AppleScript's text item delimiters to linefeed
		set outLines to text items of out
		set AppleScript's text item delimiters to ""
		-- First line is the "Herding windows to…" banner; the rest is the result.
		if (count of outLines) > 1 then
			set AppleScript's text item delimiters to linefeed
			set body to (items 2 thru -1 of outLines) as text
			set AppleScript's text item delimiters to ""
		else
			set body to out
		end if
		display notification body with title "herd ✓ Done"
	on error errMsg
		display notification errMsg with title "herd ✗ Failed"
	end try
end run
