//! The macOS event loop, and the parts of the menu that `tray-icon` does not cover.

pub mod hotkey;
mod search;

use crate::daemon::AppState;
use crate::tray::MainCmd;
use clio_core::config::Config;
use clio_core::store::Item;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{msg_send, sel, AllocAnyThread, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem};
use objc2_foundation::{
    MainThreadMarker, NSActivityOptions, NSInteger, NSProcessInfo, NSRunLoop, NSSize, NSString,
};
use std::cell::Cell;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;
use tray_icon::menu::{ContextMenu, Menu};

/// How often to look whether the settings file was edited.
const SETTINGS_POLL: Duration = Duration::from_secs(2);
const PREVIEW_MAX: (f64, f64) = (340.0, 40.0);

/// Makes the system allocator return freed memory; it is read when a process starts, and ignored
/// by macOS versions that lack it. Handling a 5K screenshot briefly needs its decoded picture,
/// over 40 MB, which clio would otherwise hold for as long as it runs.
///
/// `Clio.app` sets it in its Info.plist. Do not restart the process to apply it: an app that
/// replaces itself after being opened never gets its menu bar icon.
pub const MEMORY_SETTING: &str = "MallocSpaceEfficient";

/// Runs the app until the user quits. Must be called on the main thread.
pub fn run(state: Arc<AppState>, commands: Receiver<MainCmd>) -> anyhow::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("the menu bar needs the main thread"))?;
    let app = NSApplication::sharedApplication(mtm);
    // A menu bar app: no Dock icon, no app menu.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // Without this, App Nap slows the clipboard poll and quick copies are missed.
    let _activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &NSString::from_str("Watching the clipboard"),
    );

    // The icon has to be created once the event loop is running.
    let tray_state = state.clone();
    DispatchQueue::main().exec_async(move || {
        if let Err(err) = crate::tray::start(&tray_state) {
            log::warn!("tray unavailable: {err}");
        }
        // Stays in place if the settings file is broken.
        hotkey::set(&Config::default().hotkey);
        apply_hotkey(tray_state);
    });

    std::thread::Builder::new()
        .name("clio-main-bridge".into())
        .spawn(move || {
            let changed = || std::fs::metadata(&state.paths.config_file)?.modified();
            let mut settings = changed().ok();
            loop {
                let command = match commands.recv_timeout(SETTINGS_POLL) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let latest = changed().ok();
                if latest != settings {
                    settings = latest;
                    let state = state.clone();
                    DispatchQueue::main().exec_async(move || apply_hotkey(state));
                }
                let state = state.clone();
                DispatchQueue::main().exec_async(move || match command {
                    Some(MainCmd::Refresh) => refresh(state),
                    Some(MainCmd::Quit) => {
                        crate::daemon::shutdown(&state);
                        std::process::exit(0);
                    }
                    None => {}
                });
            }
        })?;

    app.run();
    Ok(())
}

/// Reads the shortcut from the settings file. A file that is broken, perhaps because it is still
/// being edited, leaves the shortcut as it is.
fn apply_hotkey(state: Arc<AppState>) {
    let (config, warnings) = Config::load(&state.paths.config_file);
    if !warnings.is_empty() {
        log::warn!("shortcut not updated: {}", warnings.join("; "));
        hotkey::set_problem("The settings file has an error, see clio.log");
        refresh(state);
        return;
    }
    hotkey::set(&config.hotkey);
    // The menu holds the shortcut too, and shows what is wrong with it.
    refresh(state);
}

/// Rebuilds the menu, waiting until it is closed: replacing an open menu closes it.
fn refresh(state: Arc<AppState>) {
    thread_local! {
        static WAITING: Cell<bool> = const { Cell::new(false) };
    }
    if !menu_is_open() {
        crate::tray::rebuild(&state);
        return;
    }
    if WAITING.replace(true) {
        return;
    }
    let retry = move || {
        WAITING.set(false);
        refresh(state);
    };
    let when = DispatchTime::try_from(Duration::from_millis(250)).unwrap_or(DispatchTime::NOW);
    if DispatchQueue::main().after(when, retry).is_err() {
        WAITING.set(false);
    }
}

fn menu_is_open() -> bool {
    NSRunLoop::mainRunLoop()
        .currentMode()
        .is_some_and(|mode| mode.to_string() == "NSEventTrackingRunLoopMode")
}

fn ns_menu(menu: &Menu) -> Retained<NSMenu> {
    // SAFETY: `ns_menu` returns a valid NSMenu, which `menu` keeps alive during the call.
    unsafe { Retained::retain(menu.ns_menu().cast::<NSMenu>()) }.expect("a menu has an NSMenu")
}

/// Turns the first item into the search box.
pub fn add_search(menu: &Menu, state: &Arc<AppState>) {
    let ns_menu = ns_menu(menu);
    if let Some(item) = ns_menu.itemAtIndex(0) {
        item.setView(Some(&search::row(ns_menu.mtm(), state, PREVIEW_MAX.0)));
    }
}

/// Hides the last item and gives it the shortcut, so that pressing it again closes the menu, as
/// choosing any item does.
pub fn close_on_hotkey(menu: &Menu) {
    let ns_menu = ns_menu(menu);
    let Some(item) = ns_menu.itemAtIndex(ns_menu.numberOfItems() - 1) else {
        return;
    };
    item.setHidden(true);
    if let Some((key, modifiers)) = hotkey::key_equivalent() {
        item.setKeyEquivalent(&NSString::from_str(&key));
        item.setKeyEquivalentModifierMask(modifiers);
        item.setAllowsKeyEquivalentWhenHidden(true);
    }
}

/// The position of the item that is selected in the open menu.
pub fn selected(menu: &Menu) -> Option<usize> {
    let ns_menu = ns_menu(menu);
    let index = ns_menu.indexOfItem(&*ns_menu.highlightedItem()?);
    usize::try_from(index).ok()
}

/// Closes the menu and does what clicking the item at `index` would do.
pub fn pick(menu: &Menu, index: usize) {
    let ns_menu = ns_menu(menu);
    ns_menu.cancelTracking();
    ns_menu.performActionForItemAtIndex(index as NSInteger);
}

/// Shows each image row as just its picture. `rows` are the items of `menu` from `first` on, in
/// order. A row whose picture cannot be loaded keeps its text.
pub fn add_previews(menu: &Menu, first: usize, rows: &[Item]) {
    let ns_menu = ns_menu(menu);
    // Drop the empty checkmark column, so pictures and text start at the left edge.
    ns_menu.setShowsStateColumn(false);
    for (index, row) in rows.iter().enumerate() {
        let Some(path) = &row.thumb_path else {
            continue;
        };
        let Some(item) = ns_menu.itemAtIndex((first + index) as NSInteger) else {
            continue;
        };
        let path = NSString::from_str(&path.to_string_lossy());
        if let Some(image) = NSImage::initWithContentsOfFile(NSImage::alloc(), &path) {
            let size = image.size();
            let (width, height) = preview_size(size.width, size.height);
            image.setSize(NSSize::new(width, height));
            // The picture replaces the text, so give screen readers the text instead.
            image.setAccessibilityDescription(Some(&item.title()));
            item.setImage(Some(&image));
            item.setTitle(&NSString::from_str(if row.pinned { "★" } else { "" }));
            always_show_image(&item);
        }
    }
}

/// macOS 27 hides menu images unless each item asks for them.
fn always_show_image(item: &NSMenuItem) {
    const VISIBLE: NSInteger = 1;
    if item.respondsToSelector(sel!(setPreferredImageVisibility:)) {
        // SAFETY: the selector exists and takes an NSInteger enum, `NSMenuItemImageVisibility`.
        let _: () = unsafe { msg_send![item, setPreferredImageVisibility: VISIBLE] };
    }
}

/// Fits a picture into the preview box, keeping its shape and never enlarging it.
fn preview_size(width: f64, height: f64) -> (f64, f64) {
    let (max_width, max_height) = PREVIEW_MAX;
    let scale = (max_width / width).min(max_height / height).min(1.0);
    ((width * scale).max(1.0), (height * scale).max(1.0))
}

#[cfg(test)]
mod tests {
    use super::preview_size;

    #[test]
    fn previews_fit_the_menu_and_keep_their_shape() {
        assert_eq!(preview_size(256.0, 144.0), (40.0 * 256.0 / 144.0, 40.0));
        assert_eq!(preview_size(100.0, 256.0), (15.625, 40.0));
        assert_eq!(preview_size(680.0, 60.0), (340.0, 30.0));
    }

    #[test]
    fn small_images_are_not_enlarged() {
        assert_eq!(preview_size(16.0, 16.0), (16.0, 16.0));
        assert_eq!(preview_size(680.0, 1.0), (340.0, 1.0));
    }
}
