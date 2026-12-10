-- herd for macOS: move all windows to the built-in display and zoom them natively.
-- Usage: osascript move-and-zoom.applescript [--verbose]
--
-- LEGACY PROTOTYPE: superseded by the native CLI, which ports this logic:
--   herd --display builtin --layout zoom [--verbose]
-- Kept as a dependency-free fallback; remove once the CLI has been in daily use.

use AppleScript version "2.4"
use framework "AppKit"
use framework "ApplicationServices"
use scripting additions

on run argv
	-- ===== Options =====
	set verboseMode to false
	try
		repeat with a in argv
			set aText to (a as text)
			if aText is "--verbose" or aText is "-v" then set verboseMode to true
		end repeat
	end try
	
	-- ===== Display detection (proven logic, unchanged) =====
	set targetScreen to missing value
	set screens to current application's NSScreen's screens()
	
	repeat with s in screens
		set screenNumber to ((s's deviceDescription()'s objectForKey:"NSScreenNumber") as integer)
		if (current application's CGDisplayIsBuiltin(screenNumber)) as boolean then
			set targetScreen to s
			exit repeat
		end if
	end repeat
	
	if targetScreen is missing value then
		error "Built-in display not found."
	end if
	
	set mainFrame to (current application's NSScreen's mainScreen())'s frame()
	set targetFrame to targetScreen's visibleFrame()
	
	set mainOrigin to item 1 of mainFrame
	set mainSize to item 2 of mainFrame
	set targetOrigin to item 1 of targetFrame
	set targetSize to item 2 of targetFrame
	
	set mainTop to (item 2 of mainOrigin) + (item 2 of mainSize)
	set targetTop to (item 2 of targetOrigin) + (item 2 of targetSize)
	
	set marginX to 20
	set marginTop to 40
	set marginBottom to 20
	
	set destX to (item 1 of targetOrigin) + marginX
	set destY to mainTop - targetTop + marginTop
	
	set targetWidth to (item 1 of targetSize) - (2 * marginX)
	set targetHeight to (item 2 of targetSize) - marginTop - marginBottom
	
	set screenLeft to (item 1 of targetOrigin)
	set screenRight to screenLeft + (item 1 of targetSize)
	
	-- Shrunk size used to force the window out of its zoomed state before zooming
	set shrinkW to (round (targetWidth * 0.6) rounding down)
	set shrinkH to (round (targetHeight * 0.6) rounding down)
	
	-- ===== Counters and per-window log =====
	set movedCount to 0
	set zoomCount to 0
	set fallbackCount to 0
	set skipCount to 0
	set errorCount to 0
	set details to {}
	
	tell application "System Events"
		set procList to every application process whose visible is true
		
		repeat with p in procList
			set appName to "?"
			set winList to {}
			try
				set appName to name of p
				set winList to windows of p
			on error errMsg
				set errorCount to errorCount + 1
				set end of details to "ERROR  " & appName & ": couldn't list windows — " & errMsg
			end try
			
			repeat with w in winList
				set label to appName & " — (untitled)"
				try
					set t to name of w
					if t is not missing value and t is not "" then set label to appName & " — " & t
				end try
				
				try
					-- ---- Eligibility checks ----
					set winSubrole to "(none)"
					try
						set winSubrole to (subrole of w) as text
					end try
					set isMin to false
					try
						set isMin to (value of attribute "AXMinimized" of w)
					end try
					set isFS to false
					try
						set isFS to (value of attribute "AXFullScreen" of w)
					end try
					
					if winSubrole is not "AXStandardWindow" then
						set skipCount to skipCount + 1
						set end of details to "SKIP   " & label & ": subrole " & winSubrole
					else if isMin is true then
						set skipCount to skipCount + 1
						set end of details to "SKIP   " & label & ": minimized"
					else if isFS is true then
						set skipCount to skipCount + 1
						set end of details to "SKIP   " & label & ": in full-screen mode"
					else
						-- ---- Move (proven pattern) ----
						set position of w to {destX, destY}
						delay 0.1
						set movedCount to movedCount + 1
						
						set needFallback to true
						set fallbackReason to ""
						
						-- ---- Native zoom via AXZoomWindow on the green button ----
						set zb to missing value
						try
							set zb to value of attribute "AXFullScreenButton" of w
						end try
						
						set canZoom to false
						if zb is not missing value then
							try
								if (name of every action of zb) contains "AXZoomWindow" then set canZoom to true
							end try
						end if
						
						if not canZoom then
							set fallbackReason to "AXZoomWindow not offered"
						else
							-- Force the un-zoomed state so zoom can't toggle the window back.
							try
								set size of w to {shrinkW, shrinkH}
								delay 0.15
								set position of w to {destX, destY}
								delay 0.1
							end try
							
							set preSize to size of w
							try
								perform action "AXZoomWindow" of zb
								delay 0.4 -- allow the zoom animation to finish
								set postSize to size of w
								set postPos to position of w
								set postX to item 1 of postPos
								
								if postSize is preSize then
									set fallbackReason to "zoom had no effect"
								else if (postX < screenLeft) or (postX ≥ screenRight) then
									set fallbackReason to "zoom landed off the built-in display"
								else
									set needFallback to false
									set zoomCount to zoomCount + 1
									set end of details to "ZOOM   " & label & ": " & (item 1 of postSize) & "×" & (item 2 of postSize)
								end if
							on error errMsg
								set fallbackReason to "AXZoomWindow failed — " & errMsg
							end try
						end if
						
						-- ---- Fallback: resize to fill the display ----
						if needFallback then
							try
								set size of w to {targetWidth, targetHeight}
								delay 0.1
								set position of w to {destX, destY}
								delay 0.1
								set actualSize to size of w
								set fallbackCount to fallbackCount + 1
								set msg to "RESIZE " & label & " (" & fallbackReason & "): " & (item 1 of actualSize) & "×" & (item 2 of actualSize)
								if actualSize is not {targetWidth, targetHeight} then set msg to msg & " — app constrained size"
								set end of details to msg
							on error errMsg
								set errorCount to errorCount + 1
								set end of details to "ERROR  " & label & ": resize fallback failed (" & fallbackReason & ") — " & errMsg
							end try
						end if
					end if
				on error errMsg
					set errorCount to errorCount + 1
					set end of details to "ERROR  " & label & ": " & errMsg
				end try
			end repeat
		end repeat
	end tell
	
	-- ===== Report =====
	set summary to "Herd: " & movedCount & " moved · " & zoomCount & " zoomed · " & fallbackCount & " resized · " & skipCount & " skipped · " & errorCount & " errors"
	
	if verboseMode then
		set shownLines to details
	else
		set shownLines to {}
		repeat with d in details
			set dText to d as text
			if dText starts with "RESIZE" or dText starts with "ERROR" then set end of shownLines to dText
		end repeat
	end if
	
	if (count of shownLines) is 0 then return summary
	
	set oldTID to AppleScript's text item delimiters
	set AppleScript's text item delimiters to linefeed
	set detailText to shownLines as text
	set AppleScript's text item delimiters to oldTID
	
	return summary & linefeed & detailText
end run