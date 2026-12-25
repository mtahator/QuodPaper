//! Mouse and keys for the end-to-end suites (feature `test-input`, never in a released app): events
//! handed to the app's own window, as the system hands them, so that `WebKit` does with them what it
//! does for a person. Nothing outside the app is touched, and no permission is needed.

use ep_os::{OsError, Result};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSWindow};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};

/// Keys held, as the `DevTools` protocol counts them: 1 Alt, 2 Ctrl, 4 Cmd, 8 Shift.
fn held(modifiers: u32) -> NSEventModifierFlags {
    [
        (1, NSEventModifierFlags::Option),
        (2, NSEventModifierFlags::Control),
        (4, NSEventModifierFlags::Command),
        (8, NSEventModifierFlags::Shift),
    ]
    .into_iter()
    .filter(|(bit, _)| modifiers & bit != 0)
    .fold(NSEventModifierFlags::empty(), |all, (_, f)| all | f)
}

fn window() -> Result<(Retained<NSApplication>, Retained<NSWindow>)> {
    let main = MainThreadMarker::new().ok_or(OsError::Unsupported("input from another thread"))?;
    let app = NSApplication::sharedApplication(main);
    let window = app
        .mainWindow()
        .or_else(|| app.windows().firstObject())
        .ok_or(OsError::Unsupported("input without a window"))?;
    Ok((app, window))
}

fn now() -> f64 {
    NSProcessInfo::processInfo().systemUptime()
}

/// One mouse event at a place of the page (from its top left corner): `pressed`, `moved` with the
/// button held, or `released`.
///
/// # Errors
/// No window, not the main thread, or an unknown kind.
pub fn mouse(kind: &str, x: f64, y: f64, right: bool, clicks: isize, modifiers: u32) -> Result<()> {
    let kind = match (kind, right) {
        ("pressed", false) => NSEventType::LeftMouseDown,
        ("moved", false) => NSEventType::LeftMouseDragged,
        ("released", false) => NSEventType::LeftMouseUp,
        ("pressed", true) => NSEventType::RightMouseDown,
        ("moved", true) => NSEventType::RightMouseDragged,
        ("released", true) => NSEventType::RightMouseUp,
        _ => return Err(OsError::Unsupported("this mouse event")),
    };
    let (app, window) = window()?;
    // The page is below the title bar, which the content view reaches under.
    let height = window.contentLayoutRect().size.height;
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        NSPoint::new(x, height - y),
        held(modifiers),
        now(),
        window.windowNumber(),
        None,
        0,
        clicks,
        1.0,
    )
    .ok_or(OsError::Unsupported("this mouse event"))?;
    app.sendEvent(&event);
    Ok(())
}

/// One key going down or up: what it types, and its number on the keyboard.
///
/// # Errors
/// No window, or not the main thread.
pub fn key(down: bool, types: &str, code: u16, modifiers: u32) -> Result<()> {
    let (app, window) = window()?;
    let types = NSString::from_str(types);
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        if down { NSEventType::KeyDown } else { NSEventType::KeyUp },
        NSPoint::new(0.0, 0.0),
        held(modifiers),
        now(),
        window.windowNumber(),
        None,
        &types,
        &types,
        false,
        code,
    )
    .ok_or(OsError::Unsupported("this key"))?;
    app.sendEvent(&event);
    Ok(())
}
