use std::ptr::NonNull;

use anyhow::{Context, Result, anyhow, bail};
use log::debug;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplicationActivationPolicy, NSScreen, NSWorkspace};
use objc2_application_services::{
    AXError, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType,
    kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::CGDisplayIsBuiltin;
use objc2_foundation::{NSNumber, ns_string};

use super::WindowScan;
use crate::monitor::{self, MonitorInfo, Rect};
use crate::snapshot::WindowSnapshot;
use crate::window::{self, WindowInfo};

/// Retained Accessibility element for the window.
pub type WindowHandle = CFRetained<AXUIElement>;

pub const SUPPORTS_ZOOM: bool = true;

pub const MOVE_FAILURE_HINT: &str = "";

/// Upper bound on how long a single Accessibility call may block on an unresponsive app.
const AX_TIMEOUT_SECS: f32 = 1.0;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    // Private but long-stable API (used by Rectangle, yabai, AeroSpace) mapping an AX window to
    // its CGWindowID, which is what lets undo find the same window again.
    fn _AXUIElementGetWindow(element: &AXUIElement, window_id: *mut u32) -> AXError;
}

pub fn init() -> Result<()> {
    let options = CFDictionary::<CFString, CFBoolean>::from_slices(
        &[unsafe { kAXTrustedCheckOptionPrompt }],
        &[CFBoolean::new(true)],
    );
    // Shows the system prompt (once) if this process isn't yet allowed to control other apps.
    if !unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) } {
        bail!(
            "herd needs Accessibility permission to move windows.\n\
             Allow the app that runs herd (your terminal, or herd.app) in\n\
             System Settings → Privacy & Security → Accessibility, then run herd again."
        );
    }
    Ok(())
}

fn main_thread() -> Result<MainThreadMarker> {
    MainThreadMarker::new().context("herd must run on the main thread")
}

/// Convert an AppKit rect (bottom-left origin, y up) to global top-left coordinates,
/// the space used by Accessibility and CoreGraphics.
fn to_global(r: CGRect, primary_height: f64) -> Rect {
    let left = r.origin.x.round() as i32;
    let top = (primary_height - (r.origin.y + r.size.height)).round() as i32;
    Rect {
        left,
        top,
        right: left + r.size.width.round() as i32,
        bottom: top + r.size.height.round() as i32,
    }
}

pub fn enumerate_monitors() -> Result<Vec<MonitorInfo>> {
    let screens = NSScreen::screens(main_thread()?);
    // The first screen holds the menu bar and defines the global coordinate origin.
    // (NSScreen::mainScreen is the screen with the key window, which may differ.)
    let primary_height = screens
        .firstObject()
        .context("No displays found")?
        .frame()
        .size
        .height;

    let monitors = screens
        .iter()
        .enumerate()
        .map(|(i, screen)| {
            let display_id = screen
                .deviceDescription()
                .objectForKey(ns_string!("NSScreenNumber"))
                .and_then(|n| n.downcast::<NSNumber>().ok())
                .map(|n| n.unsignedIntValue())
                .unwrap_or(0);
            MonitorInfo {
                handle: display_id as isize,
                index: 0,
                device_name: screen.localizedName().to_string(),
                rect: to_global(screen.frame(), primary_height),
                work_area: to_global(screen.visibleFrame(), primary_height),
                is_primary: i == 0,
                is_builtin: display_id != 0 && CGDisplayIsBuiltin(display_id),
            }
        })
        .collect();
    Ok(monitors)
}

fn ax_error_name(err: AXError) -> String {
    let name = match err {
        AXError::Failure => "failure",
        AXError::IllegalArgument => "illegal argument",
        AXError::InvalidUIElement => "window no longer exists",
        AXError::CannotComplete => "app not responding",
        AXError::AttributeUnsupported => "attribute unsupported",
        AXError::ActionUnsupported => "action unsupported",
        AXError::NoValue => "no value",
        AXError::APIDisabled => "Accessibility permission missing",
        AXError::NotImplemented => "not implemented by app",
        _ => return format!("AXError {}", err.0),
    };
    name.to_string()
}

fn check(err: AXError, what: &str) -> Result<()> {
    if err == AXError::Success {
        Ok(())
    } else {
        Err(anyhow!("{what}: {}", ax_error_name(err)))
    }
}

fn attr(element: &AXUIElement, name: &'static str) -> Result<CFRetained<CFType>, AXError> {
    let name = CFString::from_static_str(name);
    let mut value: *const CFType = std::ptr::null();
    let err = unsafe { element.copy_attribute_value(&name, NonNull::from(&mut value)) };
    if err != AXError::Success {
        return Err(err);
    }
    // SAFETY: Copy* functions return a +1 reference that we now own.
    NonNull::new(value as *mut CFType)
        .map(|p| unsafe { CFRetained::from_raw(p) })
        .ok_or(AXError::NoValue)
}

fn attr_string(element: &AXUIElement, name: &'static str) -> Option<String> {
    let v = attr(element, name).ok()?;
    v.downcast_ref::<CFString>().map(|s| s.to_string())
}

fn attr_bool(element: &AXUIElement, name: &'static str) -> bool {
    attr(element, name)
        .ok()
        .and_then(|v| v.downcast_ref::<CFBoolean>().map(|b| b.as_bool()))
        .unwrap_or(false)
}

fn attr_value<T: Default>(element: &AXUIElement, name: &'static str, ty: AXValueType) -> Option<T> {
    let v = attr(element, name).ok()?;
    let value = v.downcast_ref::<AXValue>()?;
    let mut out = T::default();
    let ok = unsafe { value.value(ty, NonNull::from(&mut out).cast()) };
    ok.then_some(out)
}

fn frame(element: &AXUIElement) -> Option<Rect> {
    let p: CGPoint = attr_value(element, "AXPosition", AXValueType::CGPoint)?;
    let s: CGSize = attr_value(element, "AXSize", AXValueType::CGSize)?;
    let left = p.x.round() as i32;
    let top = p.y.round() as i32;
    Some(Rect {
        left,
        top,
        right: left + s.width.round() as i32,
        bottom: top + s.height.round() as i32,
    })
}

fn set_value<T>(
    element: &AXUIElement,
    name: &'static str,
    ty: AXValueType,
    mut v: T,
) -> Result<()> {
    let value = unsafe { AXValue::new(ty, NonNull::from(&mut v).cast()) }
        .context("Could not create AXValue")?;
    let err = unsafe { element.set_attribute_value(&CFString::from_static_str(name), &value) };
    check(err, name)
}

fn window_id(element: &AXUIElement) -> Option<u32> {
    let mut id = 0u32;
    let err = unsafe { _AXUIElementGetWindow(element, &mut id) };
    (err == AXError::Success && id != 0).then_some(id)
}

/// All AX windows of an app, or the AX error if the app couldn't be queried.
fn app_windows(pid: i32) -> Result<Vec<CFRetained<AXUIElement>>, AXError> {
    let app = unsafe { AXUIElement::new_application(pid) };
    unsafe { app.set_messaging_timeout(AX_TIMEOUT_SECS) };
    let value = attr(&app, "AXWindows")?;
    let array = value.downcast::<CFArray>().map_err(|_| AXError::Failure)?;
    // SAFETY: AXWindows is documented to be an array of AXUIElements.
    let array = unsafe { CFRetained::cast_unchecked::<CFArray<AXUIElement>>(array) };
    Ok(array.to_vec())
}

pub fn enumerate_windows(monitors: &[MonitorInfo]) -> Result<WindowScan> {
    let mut scan = WindowScan::default();
    let own_pid = std::process::id() as i32;

    for app in NSWorkspace::sharedWorkspace().runningApplications().iter() {
        // Only regular, unhidden apps (what has a Dock icon and visible windows).
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular || app.isHidden() {
            continue;
        }
        let pid = app.processIdentifier();
        if pid == own_pid {
            continue;
        }
        let app_name = app
            .localizedName()
            .map(|n| n.to_string())
            .unwrap_or_else(|| format!("pid {pid}"));

        let ax_windows = match app_windows(pid) {
            Ok(w) => w,
            Err(AXError::NoValue) => continue,
            Err(e) => {
                debug!("{app_name}: couldn't list windows ({})", ax_error_name(e));
                if e != AXError::AttributeUnsupported {
                    scan.skipped.push((
                        app_name.clone(),
                        format!("couldn't list windows ({})", ax_error_name(e)),
                    ));
                }
                continue;
            }
        };

        for element in ax_windows {
            let title = attr_string(&element, "AXTitle").unwrap_or_default();
            let label = window::label(&app_name, &title);
            let subrole = attr_string(&element, "AXSubrole").unwrap_or_else(|| "(none)".into());

            let skip_reason = if subrole != "AXStandardWindow" {
                Some(format!("subrole {subrole}"))
            } else if attr_bool(&element, "AXMinimized") {
                Some("minimized".to_string())
            } else if attr_bool(&element, "AXFullScreen") {
                Some("in full-screen mode".to_string())
            } else {
                None
            };
            if let Some(reason) = skip_reason {
                scan.skipped.push((label, reason));
                continue;
            }

            let Some(rect) = frame(&element) else {
                scan.skipped
                    .push((label, "couldn't read frame".to_string()));
                continue;
            };

            scan.windows.push(WindowInfo {
                id: window_id(&element).unwrap_or(0) as isize,
                pid,
                app: app_name.clone(),
                title,
                rect,
                monitor_handle: monitor::monitor_for_rect(monitors, &rect)
                    .map(|m| m.handle)
                    .unwrap_or(0),
                handle: element,
            });
        }
    }

    Ok(scan)
}

pub fn set_frame(window: &WindowInfo, x: i32, y: i32, size: Option<(i32, i32)>) -> Result<()> {
    let el = &window.handle;
    let point = CGPoint::new(x as f64, y as f64);
    match size {
        None => set_value(el, "AXPosition", AXValueType::CGPoint, point),
        Some((w, h)) => {
            let size = CGSize::new(w as f64, h as f64);
            // Size → position → size: apps clamp size to the display the window is on,
            // so resize again once it has arrived on the target display.
            let _ = set_value(el, "AXSize", AXValueType::CGSize, size);
            set_value(el, "AXPosition", AXValueType::CGPoint, point)?;
            set_value(el, "AXSize", AXValueType::CGSize, size)
        }
    }
}

pub fn window_frame(window: &WindowInfo) -> Result<Rect> {
    frame(&window.handle).context("couldn't read window frame")
}

/// Perform the green button's zoom (`AXZoomWindow`), not full screen.
pub fn zoom_window(window: &WindowInfo) -> Result<bool> {
    let Ok(button) = attr(&window.handle, "AXFullScreenButton") else {
        return Ok(false);
    };
    let Ok(button) = button.downcast::<AXUIElement>() else {
        return Ok(false);
    };

    let action = CFString::from_static_str("AXZoomWindow");
    let mut names: *const CFArray = std::ptr::null();
    let err = unsafe { button.copy_action_names(NonNull::from(&mut names)) };
    let Some(names) = NonNull::new(names as *mut CFArray) else {
        return Ok(false);
    };
    // SAFETY: +1 reference from a Copy* function; action names are CFStrings.
    let names =
        unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(CFRetained::from_raw(names)) };
    if err != AXError::Success || !names.iter().any(|n| *n == *action) {
        return Ok(false);
    }

    check(unsafe { button.perform_action(&action) }, "AXZoomWindow")?;
    Ok(true)
}

/// Re-locate a snapshotted window by owning pid and CGWindowID.
pub fn find_window(ws: &WindowSnapshot) -> std::result::Result<WindowInfo, String> {
    if ws.pid == 0 || ws.hwnd == 0 {
        return Err("snapshot has no window identity".to_string());
    }
    let windows = app_windows(ws.pid).map_err(|_| "window no longer exists".to_string())?;
    let element = windows
        .into_iter()
        .find(|el| window_id(el).map(|id| id as isize) == Some(ws.hwnd))
        .ok_or_else(|| "window no longer exists".to_string())?;
    let title = attr_string(&element, "AXTitle").unwrap_or_default();
    let rect = frame(&element).unwrap_or(ws.rect);
    Ok(WindowInfo {
        id: ws.hwnd,
        pid: ws.pid,
        app: ws.app.clone(),
        title,
        rect,
        monitor_handle: 0,
        handle: element,
    })
}
