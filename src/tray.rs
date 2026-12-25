use crate::daemon::AppState;
use clio_core::store::{Item, Kind};
#[cfg(not(target_os = "macos"))]
use std::cell::Cell;
use std::cell::RefCell;
use std::sync::Arc;
#[cfg(target_os = "macos")]
use tray_icon::menu::MenuItemKind;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy)]
pub enum MainCmd {
    Refresh,
    Quit,
}

/// A checked item brings back the empty column that the macOS menu hides, so there the labels show
/// the state instead.
const SHOW_CHECKS: bool = !cfg!(target_os = "macos");

pub(crate) const MENU_ITEMS: usize = 10;
/// Starts the menu id of each history item.
const ITEM: &str = "item:";
/// The row shown when there is no history, or nothing matches the search.
const NO_ROWS: &str = "none";
/// The search box comes before the history.
#[cfg(target_os = "macos")]
const HISTORY_START: usize = 1;

struct TrayHandles {
    icon: TrayIcon,
    #[cfg(target_os = "macos")]
    menu: Menu,
}

thread_local! {
    static TRAY: RefCell<Option<TrayHandles>> = const { RefCell::new(None) };
}

pub fn start(state: &Arc<AppState>) -> anyhow::Result<()> {
    // Unread mouse events over the icon would otherwise queue up for as long as clio runs.
    #[cfg(target_os = "macos")]
    tray_icon::TrayIconEvent::set_event_handler(Some(|_| {}));

    let menu = build_menu(state)?;
    let icon = Icon::from_rgba(icon_rgba(), 32, 32)?;
    let builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu.clone()))
        .with_tooltip("clio — clipboard history");
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon);
    let tray = builder.build()?;

    let st = state.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        #[cfg(not(target_os = "macos"))]
        handle_menu(st.clone(), event.id.0.as_str());
        // macOS calls this on the main thread, which must not wait for the clipboard.
        #[cfg(target_os = "macos")]
        {
            let st = st.clone();
            std::thread::spawn(move || handle_menu(st, event.id.0.as_str()));
        }
    }));

    TRAY.with(|slot| {
        *slot.borrow_mut() = Some(TrayHandles {
            icon: tray,
            #[cfg(target_os = "macos")]
            menu,
        })
    });
    Ok(())
}

pub fn rebuild(state: &Arc<AppState>) {
    let menu = match build_menu(state) {
        Ok(menu) => menu,
        Err(err) => {
            log::warn!("tray menu rebuild failed: {err}");
            return;
        }
    };
    TRAY.with(|slot| {
        if let Some(handles) = slot.borrow_mut().as_mut() {
            handles.icon.set_menu(Some(Box::new(menu.clone())));
            #[cfg(target_os = "macos")]
            {
                handles.menu = menu;
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
thread_local! {
    /// What the icon was last told, so that a refresh does not tell it again.
    static VISIBLE: Cell<bool> = const { Cell::new(true) };
}

/// Shows or hides the icon. To the panel a hidden icon is a "Passive" one, which it does not draw.
/// Call it on the thread that started the tray.
#[cfg(not(target_os = "macos"))]
pub fn set_visible(visible: bool) {
    TRAY.with(|slot| {
        let Some(handles) = &*slot.borrow() else {
            return;
        };
        if VISIBLE.replace(visible) == visible {
            return;
        }
        if let Err(err) = handles.icon.set_visible(visible) {
            log::warn!("tray icon visibility failed: {err}");
        }
    });
}

/// How far the Linux icon has come. It is not made when clio starts: a Shell extension that
/// already runs then attaches first, and an icon made before that would show for a moment next
/// to the extension's.
#[cfg(not(target_os = "macos"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconState {
    NotStarted,
    Started,
    /// It could not be made, for example without a session bus.
    Unavailable,
}

#[cfg(not(target_os = "macos"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconStep {
    Nothing,
    Start,
    /// Build the menu again, and show the icon if it was hidden.
    Show,
    Hide,
}

/// What a refresh does to the icon. `attached` says whether a Shell extension shows the menu,
/// and `grace_over` whether the time that one has to attach after clio started is over.
#[cfg(not(target_os = "macos"))]
pub(crate) fn icon_step(attached: bool, grace_over: bool, icon: IconState) -> IconStep {
    match (icon, attached) {
        (IconState::Started, true) => IconStep::Hide,
        (IconState::Started, false) => IconStep::Show,
        (IconState::NotStarted, false) if grace_over => IconStep::Start,
        // Nothing is made only to be hidden, and a failure is not repeated at every refresh.
        (IconState::NotStarted | IconState::Unavailable, _) => IconStep::Nothing,
    }
}

#[cfg(not(target_os = "macos"))]
thread_local! {
    static ICON: Cell<IconState> = const { Cell::new(IconState::NotStarted) };
}

/// Makes, shows or hides the icon, so that clio has one icon: its own, unless a Shell extension
/// shows one. Call it on the thread that would have started the tray.
#[cfg(not(target_os = "macos"))]
pub fn sync_icon(state: &Arc<AppState>, attached: bool, grace_over: bool) {
    match icon_step(attached, grace_over, ICON.get()) {
        IconStep::Nothing => {}
        IconStep::Start => match start(state) {
            Ok(()) => ICON.set(IconState::Started),
            Err(err) => {
                log::warn!("tray unavailable: {err}");
                ICON.set(IconState::Unavailable);
            }
        },
        // Nobody saw the menu of a hidden icon, so it was not kept up to date.
        IconStep::Show => {
            rebuild(state);
            set_visible(true);
        }
        IconStep::Hide => set_visible(false),
    }
}

/// Safe to call from any thread; asks the main thread to rebuild the menu.
pub fn sync_async(state: &Arc<AppState>) {
    if let Some(tx) = state.main_tx.lock().unwrap().as_ref() {
        let _ = tx.send(MainCmd::Refresh);
    }
}

fn handle_menu(st: Arc<AppState>, id: &str) {
    if let Some(rest) = id.strip_prefix(ITEM) {
        if let Ok(item_id) = rest.parse::<i64>() {
            if let Err(err) = crate::capture::copy_item(&st, item_id) {
                log::warn!("menu copy failed: {err}");
            }
            sync_async(&st);
        }
        return;
    }

    match id {
        "pause" => {
            let paused = {
                let mut store = st.store.lock().unwrap();
                let next = !store.is_paused().unwrap_or(false);
                if let Err(err) = st.set_paused(&mut store, next) {
                    log::warn!("pause failed: {err}");
                }
                next
            };
            crate::trace!("capture paused={paused}");
            sync_async(&st);
        }
        "autostart" => {
            match crate::cli::toggle_autostart(&st.paths) {
                Ok(enabled) => crate::trace!("autostart enabled={enabled}"),
                Err(err) => log::warn!("autostart failed: {err}"),
            }
            sync_async(&st);
        }
        "clear" => {
            match st.store.lock().unwrap().clear_all() {
                Ok(removed) => crate::trace!("cleared {removed} items"),
                Err(err) => log::warn!("clear failed: {err}"),
            }
            sync_async(&st);
        }
        "settings" => {
            if let Err(err) = crate::cli::open_settings(&st.paths) {
                log::warn!("settings failed: {err}");
            }
        }
        "quit" => {
            st.quit.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(tx) = st.main_tx.lock().unwrap().as_ref() {
                let _ = tx.send(MainCmd::Quit);
            }
        }
        NO_ROWS | "warning" | "close" => {}
        other => log::debug!("unknown tray action {other}"),
    }
}

fn build_menu(state: &Arc<AppState>) -> anyhow::Result<Menu> {
    let rows = state.store.lock().unwrap().list("", MENU_ITEMS)?;

    let recent = history_items(&rows);

    let empty = MenuItem::with_id(
        NO_ROWS,
        "No history yet",
        false,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let separator = PredefinedMenuItem::separator();
    let pause = CheckMenuItem::with_id(
        "pause",
        if state.store.lock().unwrap().is_paused().unwrap_or(false) {
            "Resume capture"
        } else {
            "Pause capture"
        },
        true,
        SHOW_CHECKS && state.store.lock().unwrap().is_paused().unwrap_or(false),
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let launches_at_startup = crate::autostart::is_enabled(&state.paths.autostart_file);
    let autostart = CheckMenuItem::with_id(
        "autostart",
        if !SHOW_CHECKS && launches_at_startup {
            "Launch at startup  ✓"
        } else {
            "Launch at startup"
        },
        true,
        SHOW_CHECKS && launches_at_startup,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let settings = MenuItem::with_id(
        "settings",
        "Settings…",
        true,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let clear = MenuItem::with_id(
        "clear",
        "Clear history",
        true,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let separator2 = PredefinedMenuItem::separator();
    let quit = MenuItem::with_id(
        "quit",
        "Quit",
        true,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );

    let mut refs: Vec<&dyn tray_icon::menu::IsMenuItem> = recent
        .iter()
        .map(|i| i as &dyn tray_icon::menu::IsMenuItem)
        .collect();
    if recent.is_empty() {
        refs.push(&empty);
    }
    #[cfg(target_os = "macos")]
    let search = MenuItem::with_id(
        "search",
        "Search",
        // As a selectable item it would lose the keyboard when another row is selected.
        false,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    #[cfg(target_os = "macos")]
    refs.insert(0, &search);
    #[cfg(target_os = "macos")]
    let blocked = state.watcher.last_error.lock().unwrap().clone().map(|err| {
        MenuItem::with_id(
            "warning",
            format!("⚠ {err}"),
            false,
            None::<tray_icon::menu::accelerator::Accelerator>,
        )
    });
    #[cfg(target_os = "macos")]
    if let Some(blocked) = &blocked {
        refs.push(blocked);
    }
    #[cfg(target_os = "macos")]
    let hotkey_problem = crate::macos::hotkey::problem().map(|problem| {
        MenuItem::with_id(
            "warning",
            format!("⚠ {}", problem.replace('&', "&&")),
            false,
            None::<tray_icon::menu::accelerator::Accelerator>,
        )
    });
    #[cfg(target_os = "macos")]
    if let Some(problem) = &hotkey_problem {
        refs.push(problem);
    }
    refs.push(&separator);
    refs.push(&pause);
    refs.push(&autostart);
    refs.push(&settings);
    refs.push(&clear);
    refs.push(&separator2);
    refs.push(&quit);
    #[cfg(target_os = "macos")]
    let close = MenuItem::with_id(
        "close",
        "Close",
        true,
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    #[cfg(target_os = "macos")]
    refs.push(&close);
    let menu = Menu::with_items(&refs)?;
    #[cfg(target_os = "macos")]
    {
        crate::macos::add_search(&menu, state);
        crate::macos::close_on_hotkey(&menu);
        crate::macos::add_previews(&menu, HISTORY_START, &rows);
    }
    Ok(menu)
}

fn history_items(rows: &[Item]) -> Vec<MenuItem> {
    rows.iter()
        .map(|item| {
            let label = match item.kind {
                // Menus treat a single "&" as a shortcut marker and hide it.
                Kind::Text => {
                    sanitize(item.text.as_deref().unwrap_or("(empty text)"), 66).replace('&', "&&")
                }
                Kind::Image => format!("Image  ·  {}", human_bytes(item.bytes as u64)),
            };
            let label = if item.pinned {
                format!("★  {label}")
            } else if cfg!(target_os = "macos") {
                label
            } else {
                format!("   {label}")
            };
            MenuItem::with_id(
                format!("{ITEM}{}", item.id),
                label,
                true,
                None::<tray_icon::menu::accelerator::Accelerator>,
            )
        })
        .collect()
}

/// The text of a history row as the Shell extension shows it: the label of `history_items`
/// without the pin mark, the indent, or the doubled "&".
#[cfg(not(target_os = "macos"))]
pub(crate) fn row_label(item: &Item) -> String {
    match item.kind {
        Kind::Text => sanitize(item.text.as_deref().unwrap_or("(empty text)"), 66),
        Kind::Image => format!("Image  ·  {}", human_bytes(item.bytes as u64)),
    }
}

/// Shows the items that match `query` in the open menu.
#[cfg(target_os = "macos")]
pub fn search(state: &Arc<AppState>, query: &str) {
    let rows = match state.store.lock().unwrap().list(query, MENU_ITEMS) {
        Ok(rows) => rows,
        Err(err) => {
            log::warn!("search failed: {err}");
            return;
        }
    };
    if let Some(menu) = current_menu() {
        if let Err(err) = replace_history(&menu, &rows, query) {
            log::warn!("search results could not be shown: {err}");
        }
    }
}

#[cfg(target_os = "macos")]
fn replace_history(menu: &Menu, rows: &[Item], query: &str) -> anyhow::Result<()> {
    let is_history = |item: &MenuItemKind| {
        let id = item.id().0.as_str();
        id.starts_with(ITEM) || id == NO_ROWS
    };
    while menu.items().get(HISTORY_START).is_some_and(is_history) {
        menu.remove_at(HISTORY_START);
    }
    for (index, item) in history_items(rows).iter().enumerate() {
        menu.insert(item, HISTORY_START + index)?;
    }
    if rows.is_empty() {
        let none = MenuItem::with_id(
            NO_ROWS,
            if query.trim().is_empty() {
                "No history yet"
            } else {
                "No matches"
            },
            false,
            None::<tray_icon::menu::accelerator::Accelerator>,
        );
        menu.insert(&none, HISTORY_START)?;
    }
    crate::macos::add_previews(menu, HISTORY_START, rows);
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn show_menu() {
    // Showing the menu runs until it closes, so nothing may stay borrowed.
    let icon = TRAY.with(|slot| slot.borrow().as_ref().map(|handles| handles.icon.clone()));
    if let Some(icon) = icon {
        icon.show_menu();
    }
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy)]
pub enum RowAction {
    Delete,
    TogglePin,
}

/// Changes the selected history item, and shows the results of `query` again. Returns false if no
/// history item is selected.
#[cfg(target_os = "macos")]
pub fn change_selected(state: &Arc<AppState>, action: RowAction, query: &str) -> bool {
    let id = current_menu().and_then(|menu| {
        let items = menu.items();
        let id = items.get(crate::macos::selected(&menu)?)?.id();
        id.0.strip_prefix(ITEM)?.parse::<i64>().ok()
    });
    let Some(id) = id else {
        return false;
    };
    {
        let mut store = state.store.lock().unwrap();
        let result = match action {
            RowAction::Delete => store.delete(id).map(|_| ()),
            RowAction::TogglePin => store.get(id).and_then(|item| match item {
                Some(item) => store.set_pinned(id, !item.pinned),
                None => Ok(()),
            }),
        };
        if let Err(err) = result {
            log::warn!("{action:?} failed: {err}");
        }
    }
    search(state, query);
    true
}

/// Copies the top search result and closes the menu.
#[cfg(target_os = "macos")]
pub fn pick_first() {
    let Some(menu) = current_menu() else {
        return;
    };
    let is_history = |item: &MenuItemKind| item.id().0.starts_with(ITEM);
    if menu.items().get(HISTORY_START).is_some_and(is_history) {
        crate::macos::pick(&menu, HISTORY_START);
    }
}

#[cfg(target_os = "macos")]
fn current_menu() -> Option<Menu> {
    TRAY.with(|slot| slot.borrow().as_ref().map(|handles| handles.menu.clone()))
}

fn sanitize(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(ch);
            last_space = false;
        }
        if out.chars().count() >= max_chars {
            out.push('…');
            break;
        }
    }
    let out = out.trim().to_string();
    if out.is_empty() {
        "(empty text)".into()
    } else {
        out
    }
}

fn human_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn icon_rgba() -> Vec<u8> {
    // macOS recolors the icon from its opacity alone, so there the lines are cut out.
    const LINES: [u8; 4] = [90, 98, 110, if cfg!(target_os = "macos") { 0 } else { 255 }];
    let mut rgba = vec![0u8; 32 * 32 * 4];
    let mut put = |x: usize, y: usize, [r, g, b, a]: [u8; 4]| {
        let i = (y * 32 + x) * 4;
        rgba[i] = r;
        rgba[i + 1] = g;
        rgba[i + 2] = b;
        rgba[i + 3] = a;
    };
    for y in 4..29 {
        for x in 5..27 {
            put(x, y, [224, 229, 236, 255]);
        }
    }
    for y in 2..8 {
        for x in 11..21 {
            put(x, y, [150, 160, 173, 255]);
        }
    }
    for y in [11, 16, 21] {
        for x in 9..23 {
            put(x, y, LINES);
        }
    }
    rgba
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    fn item(kind: Kind, text: Option<&str>, pinned: bool) -> Item {
        Item {
            id: 1,
            hash: "hash".into(),
            kind,
            mime: "text/plain".into(),
            text: text.map(str::to_string),
            blob_path: None,
            thumb_path: None,
            bytes: 2870,
            created_at: 1,
            last_seen: 1,
            pinned,
        }
    }

    /// The Shell extension draws the pin mark itself and shows "&" as it is. Everything else in a
    /// row must read the same in both menus.
    #[test]
    fn row_label_is_the_tray_label_without_its_marks() {
        let long = "word ".repeat(40);
        let items = [
            item(Kind::Text, Some("  a\n\t b & c  "), false),
            item(Kind::Text, Some("pinned"), true),
            item(Kind::Text, Some(&long), false),
            item(Kind::Text, Some(" \n "), false),
            item(Kind::Text, None, false),
            item(Kind::Image, None, false),
            item(Kind::Image, None, true),
        ];
        let tray = history_items(&items);
        for (item, tray) in items.iter().zip(&tray) {
            let mark = if item.pinned { "★  " } else { "   " };
            let label = row_label(item);
            assert_eq!(tray.text(), format!("{mark}{}", label.replace('&', "&&")));
        }
        assert_eq!(row_label(&items[0]), "a b & c");
        assert_eq!(row_label(&items[2]).chars().count(), 67);
        assert_eq!(row_label(&items[3]), "(empty text)");
        assert_eq!(row_label(&items[5]), "Image  ·  2.8 KiB");
    }

    #[test]
    fn no_icon_is_made_while_an_extension_may_still_attach() {
        use {IconState::*, IconStep::*};
        // clio has just started. A Shell extension that already runs attaches within moments.
        assert_eq!(icon_step(false, false, NotStarted), Nothing);
        // It did, so there is nothing to hide, and nothing is made to be hidden: not on the
        // refresh that its attaching asks for, not when the grace period ends, not later.
        assert_eq!(icon_step(true, false, NotStarted), Nothing);
        assert_eq!(icon_step(true, true, NotStarted), Nothing);
    }

    #[test]
    fn the_icon_is_made_when_nobody_is_attached_after_the_grace_period() {
        use {IconState::*, IconStep::*};
        // No extension came, or the last one left.
        assert_eq!(icon_step(false, true, NotStarted), Start);
        // An icon that exists follows the attachments, with its menu built again when it returns.
        assert_eq!(icon_step(true, true, Started), Hide);
        assert_eq!(icon_step(false, true, Started), Show);
        // Nothing starts the icon in the grace period, but one that is there is never left hidden.
        assert_eq!(icon_step(true, false, Started), Hide);
        assert_eq!(icon_step(false, false, Started), Show);
    }

    #[test]
    fn an_icon_that_could_not_be_made_is_not_tried_again() {
        use {IconState::*, IconStep::*};
        for attached in [false, true] {
            for grace_over in [false, true] {
                assert_eq!(icon_step(attached, grace_over, Unavailable), Nothing);
            }
        }
    }
}
