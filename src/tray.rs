use crate::daemon::AppState;
use clio_core::store::Kind;
use std::cell::RefCell;
use std::sync::Arc;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy)]
pub enum MainCmd {
    Refresh,
    Quit,
}

struct TrayHandles {
    icon: TrayIcon,
}

thread_local! {
    static TRAY: RefCell<Option<TrayHandles>> = const { RefCell::new(None) };
}

pub fn start(state: &Arc<AppState>) -> anyhow::Result<()> {
    let menu = build_menu(state)?;
    let icon = Icon::from_rgba(icon_rgba(), 32, 32)?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("clio — clipboard history")
        .with_icon(icon)
        .build()?;

    let st = state.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        handle_menu(st.clone(), event.id.0.as_str());
    }));

    TRAY.with(|slot| *slot.borrow_mut() = Some(TrayHandles { icon: tray }));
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
        if let Some(handles) = slot.borrow().as_ref() {
            handles.icon.set_menu(Some(Box::new(menu)));
        }
    });
}

/// Safe to call from any thread; asks the main thread to rebuild the menu.
pub fn sync_async(state: &Arc<AppState>) {
    if let Some(tx) = state.main_tx.lock().unwrap().as_ref() {
        let _ = tx.send(MainCmd::Refresh);
    }
}

fn handle_menu(st: Arc<AppState>, id: &str) {
    if let Some(rest) = id.strip_prefix("item:") {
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
                if let Err(err) = store.set_paused(next) {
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
        "none" => {}
        other => log::debug!("unknown tray action {other}"),
    }
}

fn build_menu(state: &Arc<AppState>) -> anyhow::Result<Menu> {
    let rows = state.store.lock().unwrap().list("", 10)?;

    let recent: Vec<MenuItem> = rows
        .iter()
        .map(|item| {
            let label = match item.kind {
                Kind::Text => sanitize(item.text.as_deref().unwrap_or("(empty text)"), 66),
                Kind::Image => format!("Image  ·  {}", human_bytes(item.bytes as u64)),
            };
            let label = if item.pinned {
                format!("★  {label}")
            } else {
                format!("   {label}")
            };
            MenuItem::with_id(
                format!("item:{}", item.id),
                label,
                true,
                None::<tray_icon::menu::accelerator::Accelerator>,
            )
        })
        .collect();

    let empty = MenuItem::with_id(
        "none",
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
        state.store.lock().unwrap().is_paused().unwrap_or(false),
        None::<tray_icon::menu::accelerator::Accelerator>,
    );
    let autostart = CheckMenuItem::with_id(
        "autostart",
        "Launch at startup",
        true,
        crate::autostart::is_enabled(&state.paths.autostart_file),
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
    refs.push(&separator);
    refs.push(&pause);
    refs.push(&autostart);
    refs.push(&settings);
    refs.push(&clear);
    refs.push(&separator2);
    refs.push(&quit);
    Ok(Menu::with_items(&refs)?)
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
            put(x, y, [90, 98, 110, 255]);
        }
    }
    rgba
}
