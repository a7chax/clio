//! The shortcut that opens the menu from any app.
//!
//! `RegisterEventHotKey` is old but still the supported way: it needs no permission, unlike
//! watching the keyboard, and it takes the keys away from the app in front.

use dispatch2::{DispatchQueue, DispatchTime};
use objc2_app_kit::{NSEventModifierFlags, NSF1FunctionKey};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::time::Duration;

const COMMAND: u32 = 1 << 8;
const SHIFT: u32 = 1 << 9;
const OPTION: u32 = 1 << 11;
const CONTROL: u32 = 1 << 12;

/// A key and its modifiers, as Carbon numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hotkey {
    key: u32,
    modifiers: u32,
}

thread_local! {
    static HOTKEY: Cell<Option<Hotkey>> = const { Cell::new(None) };
    static REGISTERED: Cell<*mut c_void> = const { Cell::new(null_mut()) };
    static MENU_OPEN: Cell<bool> = const { Cell::new(false) };
    static PROBLEM: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Why the shortcut does not work, for the menu.
pub fn problem() -> Option<String> {
    PROBLEM.with_borrow(Clone::clone)
}

/// Replaces the shortcut. An empty `setting` turns it off. Must be called on the main thread.
pub fn set(setting: &str) {
    let parsed = parse(setting);
    HOTKEY.set(parsed.as_ref().ok().copied().flatten());
    let result = parsed.and_then(|_| update());
    if let Err(problem) = &result {
        log::warn!("{problem}");
    }
    PROBLEM.set(result.err());
}

/// Shows a problem in the menu until the next `set`, and keeps the current shortcut.
pub fn set_problem(problem: &str) {
    PROBLEM.set(Some(problem.into()));
}

/// While a menu is open, macOS holds shortcuts back and delivers them once it closes, which would
/// open it again. So the shortcut is given up, and an item in the menu takes it over.
///
/// That has to wait until the key is released. Its repeats would otherwise reach the menu item and
/// close the menu that the same press opened.
pub fn menu_opened(open: bool) {
    MENU_OPEN.set(open);
    if open && is_held() {
        let when = DispatchTime::try_from(Duration::from_millis(50)).unwrap_or(DispatchTime::NOW);
        let retry = || {
            if MENU_OPEN.get() {
                menu_opened(true);
            }
        };
        if DispatchQueue::main().after(when, retry).is_ok() {
            return;
        }
    }
    if let Err(problem) = update() {
        log::warn!("{problem}");
    }
}

fn is_held() -> bool {
    const SESSION: i32 = 0;
    HOTKEY.get().is_some_and(|hotkey| {
        // SAFETY: takes plain numbers and only reads the state of the keyboard.
        unsafe { CGEventSourceKeyState(SESSION, hotkey.key as u16) }
    })
}

/// The shortcut in the form that menu items use.
pub fn key_equivalent() -> Option<(String, NSEventModifierFlags)> {
    let hotkey = HOTKEY.get()?;
    let (name, _) = KEYS.iter().find(|(_, code)| *code == hotkey.key)?;
    let key = match function_key(name) {
        Some(number) => char::from_u32(NSF1FunctionKey + number - 1)?.to_string(),
        None if *name == "space" => " ".into(),
        None => name.to_string(),
    };
    let mut modifiers = NSEventModifierFlags::empty();
    for (carbon, flag) in [
        (COMMAND, NSEventModifierFlags::Command),
        (SHIFT, NSEventModifierFlags::Shift),
        (OPTION, NSEventModifierFlags::Option),
        (CONTROL, NSEventModifierFlags::Control),
    ] {
        if hotkey.modifiers & carbon != 0 {
            modifiers |= flag;
        }
    }
    Some((key, modifiers))
}

fn update() -> Result<(), String> {
    let previous = REGISTERED.replace(null_mut());
    if !previous.is_null() {
        // SAFETY: the reference came from RegisterEventHotKey and is released once.
        unsafe { UnregisterEventHotKey(previous) };
    }
    match HOTKEY.get() {
        Some(hotkey) if !MENU_OPEN.get() => register(hotkey),
        _ => Ok(()),
    }
}

fn parse(setting: &str) -> Result<Option<Hotkey>, String> {
    if setting.trim().is_empty() {
        return Ok(None);
    }
    let invalid = |why: &str| Err(format!("Shortcut \"{setting}\" {why}"));
    let (mut modifiers, mut key) = (0, None);
    for part in setting.split('+') {
        let part = part.trim().to_lowercase();
        modifiers |= match part.as_str() {
            "cmd" | "command" => COMMAND,
            "shift" => SHIFT,
            "opt" | "option" | "alt" => OPTION,
            "ctrl" | "control" => CONTROL,
            name => {
                let Some(code) = key_code(name) else {
                    return invalid("has an unknown key");
                };
                if key.replace((code, function_key(name).is_some())).is_some() {
                    return invalid("has more than one key");
                }
                0
            }
        };
    }
    let Some((key, works_alone)) = key else {
        return invalid("has no key");
    };
    // It would take an ordinary character away from every app.
    if !works_alone && modifiers & !SHIFT == 0 {
        return invalid("needs cmd, opt or ctrl");
    }
    Ok(Some(Hotkey { key, modifiers }))
}

fn function_key(name: &str) -> Option<u32> {
    name.strip_prefix('f')?.parse().ok()
}

/// Key positions on a US keyboard, which is how macOS numbers them.
const KEYS: &[(&str, u32)] = &[
    ("a", 0),
    ("s", 1),
    ("d", 2),
    ("f", 3),
    ("h", 4),
    ("g", 5),
    ("z", 6),
    ("x", 7),
    ("c", 8),
    ("v", 9),
    ("b", 11),
    ("q", 12),
    ("w", 13),
    ("e", 14),
    ("r", 15),
    ("y", 16),
    ("t", 17),
    ("1", 18),
    ("2", 19),
    ("3", 20),
    ("4", 21),
    ("6", 22),
    ("5", 23),
    ("9", 25),
    ("7", 26),
    ("8", 28),
    ("0", 29),
    ("o", 31),
    ("u", 32),
    ("i", 34),
    ("p", 35),
    ("l", 37),
    ("j", 38),
    ("k", 40),
    ("n", 45),
    ("m", 46),
    ("space", 49),
    ("f1", 122),
    ("f2", 120),
    ("f3", 99),
    ("f4", 118),
    ("f5", 96),
    ("f6", 97),
    ("f7", 98),
    ("f8", 100),
    ("f9", 101),
    ("f10", 109),
    ("f11", 103),
    ("f12", 111),
];

fn key_code(name: &str) -> Option<u32> {
    KEYS.iter()
        .find(|(key, _)| *key == name)
        .map(|(_, code)| *code)
}

fn register(hotkey: Hotkey) -> Result<(), String> {
    thread_local! {
        static HANDLER_INSTALLED: Cell<bool> = const { Cell::new(false) };
    }
    let id = EventHotKeyId {
        signature: u32::from_be_bytes(*b"clio"),
        id: 1,
    };
    let pressed = EventTypeSpec {
        class: u32::from_be_bytes(*b"keyb"),
        kind: 5,
    };
    let mut registered = null_mut();
    // SAFETY: Carbon calls on the main thread, with arguments that outlive them; the handler is a
    // plain function that is never removed.
    let status = unsafe {
        let target = GetEventDispatcherTarget();
        let mut status = 0;
        if !HANDLER_INSTALLED.get() {
            status = InstallEventHandler(target, on_press, 1, &pressed, null_mut(), null_mut());
            HANDLER_INSTALLED.set(status == 0);
        }
        if status == 0 {
            status =
                RegisterEventHotKey(hotkey.key, hotkey.modifiers, id, target, 0, &mut registered);
        }
        status
    };
    if status != 0 {
        return Err(format!("The shortcut could not be set up (error {status})"));
    }
    REGISTERED.set(registered);
    Ok(())
}

extern "C" fn on_press(_call: *mut c_void, _event: *mut c_void, _data: *mut c_void) -> i32 {
    crate::tray::show_menu();
    0
}

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[repr(C)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32,
        type_count: usize,
        types: *const EventTypeSpec,
        data: *mut c_void,
        installed: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: *mut c_void,
        options: u32,
        registered: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(registered: *mut c_void) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hotkey(key: u32, modifiers: u32) -> Result<Option<Hotkey>, String> {
        Ok(Some(Hotkey { key, modifiers }))
    }

    #[test]
    fn shortcuts_are_read_from_their_names() {
        assert_eq!(parse("shift+cmd+v"), hotkey(9, SHIFT | COMMAND));
        assert_eq!(parse(" Command + Shift + V "), hotkey(9, SHIFT | COMMAND));
        assert_eq!(parse("ctrl+opt+space"), hotkey(49, CONTROL | OPTION));
        assert_eq!(parse("cmd+f"), hotkey(3, COMMAND));
        assert_eq!(parse("f5"), hotkey(96, 0));
        assert_eq!(
            parse(&clio_core::config::Config::default().hotkey),
            hotkey(9, SHIFT | COMMAND)
        );
    }

    #[test]
    fn the_menu_item_gets_the_same_shortcut() {
        HOTKEY.set(parse("shift+cmd+v").unwrap());
        let modifiers = NSEventModifierFlags::Shift | NSEventModifierFlags::Command;
        assert_eq!(key_equivalent(), Some(("v".into(), modifiers)));
        HOTKEY.set(parse("ctrl+opt+f11").unwrap());
        let modifiers = NSEventModifierFlags::Control | NSEventModifierFlags::Option;
        assert_eq!(key_equivalent(), Some(("\u{F70E}".into(), modifiers)));
        HOTKEY.set(None);
        assert_eq!(key_equivalent(), None);
    }

    #[test]
    fn an_empty_shortcut_is_off() {
        assert_eq!(parse(""), Ok(None));
        assert_eq!(parse("  "), Ok(None));
    }

    #[test]
    fn unusable_shortcuts_are_refused() {
        for setting in [
            "v", "shift+v", "cmd", "cmd+", "cmd+vv", "cmd+c+v", "hyper+v", "f",
        ] {
            assert!(parse(setting).is_err(), "{setting}");
        }
    }
}
