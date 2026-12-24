//! The search box at the top of the menu.
//!
//! It is an ordinary text field inside a menu item. AppKit already sends typing to it and arrow
//! keys to the menu, so this only has to focus it, react to changes, and handle the shortcuts.

use crate::daemon::AppState;
use crate::tray::RowAction;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSControlTextEditingDelegate, NSEvent,
    NSEventModifierFlags, NSEventType, NSSearchField, NSSearchFieldDelegate, NSTextFieldDelegate,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSNotification, NSPoint, NSRect, NSSize, NSString};
use std::cell::RefCell;
use std::sync::Arc;

/// Lines the box up with the text of the other rows.
const MARGIN: f64 = 14.0;
const FIELD_HEIGHT: f64 = 24.0;
const ROW_HEIGHT: f64 = 34.0;

struct Ivars {
    state: Arc<AppState>,
    field: Retained<NSSearchField>,
    query: RefCell<String>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements that this breaks, and it has no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "ClioSearchRow"]
    #[ivars = Ivars]
    struct SearchRow;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for SearchRow {}

    impl SearchRow {
        /// Called with a window when the menu opens, and without one when it closes.
        #[unsafe(method(viewDidMoveToWindow))]
        fn did_move_to_window(&self) {
            let field = &self.ivars().field;
            let window = self.window();
            crate::macos::hotkey::menu_opened(window.is_some());
            if let Some(window) = window {
                window.makeFirstResponder(Some(field));
            } else if field.stringValue().length() > 0 {
                // The next menu starts with an empty search.
                crate::tray::sync_async(&self.ivars().state);
            }
        }
    }

    // SAFETY: the method signatures match the protocol.
    unsafe impl NSControlTextEditingDelegate for SearchRow {
        #[unsafe(method(controlTextDidChange:))]
        fn text_did_change(&self, _notification: &NSNotification) {
            let Ivars { state, field, query } = self.ivars();
            // Option+P types a character, such as π, so take it out again.
            if option_p_was_pressed(self.mtm()) {
                let query = query.borrow().clone();
                field.setStringValue(&NSString::from_str(&query));
                if !key_press(self.mtm()).is_some_and(|event| event.isARepeat()) {
                    crate::tray::change_selected(state, RowAction::TogglePin, &query);
                }
                return;
            }
            let text = field.stringValue().to_string();
            crate::tray::search(state, &text);
            query.replace(text);
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn do_command(&self, _control: &AnyObject, _editor: &AnyObject, command: Sel) -> Bool {
            let Ivars { state, query, .. } = self.ivars();
            // Option+Delete. Without a selected item it deletes a word, as in any text field.
            if command == sel!(deleteWordBackward:) {
                // Holding the keys must not go on to the next item, or to the search text.
                if key_press(self.mtm()).is_some_and(|event| event.isARepeat()) {
                    return Bool::YES;
                }
                let query = query.borrow().clone();
                return crate::tray::change_selected(state, RowAction::Delete, &query).into();
            }
            // The menu handles Return itself once a row is selected.
            if command != sel!(insertNewline:) {
                return Bool::NO;
            }
            if !self.ivars().field.stringValue().to_string().trim().is_empty() {
                crate::tray::pick_first();
            }
            Bool::YES
        }
    }

    // SAFETY: these protocols have no required methods.
    unsafe impl NSTextFieldDelegate for SearchRow {}
    unsafe impl NSSearchFieldDelegate for SearchRow {}
);

/// The key press that is being handled.
fn key_press(mtm: MainThreadMarker) -> Option<Retained<NSEvent>> {
    NSApplication::sharedApplication(mtm)
        .currentEvent()
        .filter(|event| event.r#type() == NSEventType::KeyDown)
}

fn option_p_was_pressed(mtm: MainThreadMarker) -> bool {
    key_press(mtm).is_some_and(|event| {
        let mut key = event.charactersIgnoringModifiers();
        if key.as_ref().is_some_and(|key| !key.to_string().is_ascii()) {
            // On a Russian or Greek keyboard, for example, Command gives the Latin letter.
            key = event.charactersByApplyingModifiers(NSEventModifierFlags::Command);
        }
        event.modifierFlags().contains(NSEventModifierFlags::Option)
            && key.is_some_and(|key| key.to_string().eq_ignore_ascii_case("p"))
    })
}

/// `width` is that of the widest picture, so the menu keeps its width while the rows change.
pub fn row(mtm: MainThreadMarker, state: &Arc<AppState>, width: f64) -> Retained<NSView> {
    let frame = |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let field = NSSearchField::new(mtm);
    field.setFrame(frame(
        MARGIN,
        (ROW_HEIGHT - FIELD_HEIGHT) / 2.0,
        width,
        FIELD_HEIGHT,
    ));
    field.setPlaceholderString(Some(&NSString::from_str("Type to search…")));
    field.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);

    let row = SearchRow::alloc(mtm).set_ivars(Ivars {
        state: state.clone(),
        field: field.clone(),
        query: RefCell::default(),
    });
    // SAFETY: this is NSView's designated initializer.
    let row: Retained<SearchRow> = unsafe {
        msg_send![super(row), initWithFrame: frame(0.0, 0.0, width + 2.0 * MARGIN, ROW_HEIGHT)]
    };
    row.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    row.addSubview(&field);
    // The field does not keep its delegate alive; the row does, for as long as it holds the field.
    // SAFETY: the row implements the delegate protocol.
    unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*row))) };
    Retained::into_super(row)
}
