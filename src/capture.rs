use crate::daemon::AppState;
use clio_core::store::{Ingest, Kind, Store};
use std::borrow::Cow;
use std::io::Cursor;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct CopyCmd {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub hash: String,
    pub reply: mpsc::Sender<Result<(), String>>,
}

const POLL: Duration = Duration::from_millis(350);

pub fn spawn(state: Arc<AppState>) {
    let (tx, rx) = mpsc::channel();
    *state.copy_tx.lock().unwrap() = Some(tx);
    std::thread::Builder::new()
        .name("clio-clipboard".into())
        .spawn(move || clipboard_loop(state, rx))
        .expect("failed to spawn clipboard thread");
}

fn clipboard_loop(state: Arc<AppState>, rx: mpsc::Receiver<CopyCmd>) {
    let mut clipboard = match connect(&state) {
        Some(clipboard) => clipboard,
        None => return,
    };
    state.watcher.alive.store(true, Ordering::Relaxed);
    *state.watcher.protocol.lock().unwrap() = "xwayland/arboard polling".into();
    let mut last_text: Option<String> = None;
    let mut last_image: Option<String> = None;

    while !state.quit.load(Ordering::Relaxed) {
        match rx.recv_timeout(POLL) {
            Ok(cmd) => {
                let result = apply_copy(&state, &mut clipboard, &cmd);
                let _ = cmd.reply.send(result);
            }
            Err(RecvTimeoutError::Timeout) => {
                poll(&state, &mut clipboard, &mut last_text, &mut last_image);
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    state.watcher.alive.store(false, Ordering::Relaxed);
    crate::trace!("clipboard thread stopped");
}

fn connect(state: &Arc<AppState>) -> Option<arboard::Clipboard> {
    let mut backoff = 1u64;
    while !state.quit.load(Ordering::Relaxed) {
        match arboard::Clipboard::new() {
            Ok(clipboard) => {
                state.watcher.alive.store(true, Ordering::Relaxed);
                *state.watcher.last_error.lock().unwrap() = None;
                return Some(clipboard);
            }
            Err(err) => {
                state.watcher.alive.store(false, Ordering::Relaxed);
                *state.watcher.last_error.lock().unwrap() = Some(err.to_string());
                log::warn!("clipboard connect failed: {err}");
                let deadline = Instant::now() + Duration::from_secs(backoff);
                while Instant::now() < deadline && !state.quit.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                backoff = (backoff * 2).min(30);
            }
        }
    }
    None
}

fn poll(
    state: &Arc<AppState>,
    clipboard: &mut arboard::Clipboard,
    last_text: &mut Option<String>,
    last_image: &mut Option<String>,
) {
    let paused = state.store.lock().unwrap().is_paused().unwrap_or(false);

    match clipboard.get_text() {
        Ok(text) if !text.is_empty() => {
            let hash = Store::hash_bytes(text.as_bytes());
            if last_text.as_deref() == Some(hash.as_str()) {
                return;
            }
            *last_text = Some(hash.clone());
            *last_image = None;
            if paused {
                return;
            }
            if ignored(state, &hash) {
                crate::trace!("ignored self copy {}", &hash[..12]);
                return;
            }
            ingest(state, Kind::Text, text.as_bytes(), "text/plain", &hash);
            return;
        }
        Ok(_) => {}
        Err(_) => {}
    }

    if let Ok(image) = clipboard.get_image() {
        let Some(bytes) = encode_png(&image) else {
            return;
        };
        let hash = Store::hash_bytes(&bytes);
        if last_image.as_deref() == Some(hash.as_str()) {
            return;
        }
        *last_image = Some(hash.clone());
        *last_text = None;
        if paused {
            return;
        }
        if ignored(state, &hash) {
            crate::trace!("ignored self copy {}", &hash[..12]);
            return;
        }
        ingest(state, Kind::Image, &bytes, "image/png", &hash);
    }
}

fn ignored(state: &Arc<AppState>, hash: &str) -> bool {
    state
        .ignore
        .lock()
        .unwrap()
        .as_ref()
        .map(|(expected, until)| expected == hash && Instant::now() < *until)
        .unwrap_or(false)
}

fn ingest(state: &Arc<AppState>, kind: Kind, bytes: &[u8], mime: &str, hash: &str) {
    let now = crate::daemon::now();
    let mut store = state.store.lock().unwrap();
    let result = match kind {
        Kind::Text => match std::str::from_utf8(bytes) {
            Ok(text) => store.ingest_text(text, mime, now),
            Err(_) => {
                state.watcher.dropped.fetch_add(1, Ordering::Relaxed);
                return;
            }
        },
        Kind::Image => store.ingest_image(bytes, mime, now),
    };
    match result {
        Ok(Ingest::Inserted(id)) => {
            state.watcher.captures.fetch_add(1, Ordering::Relaxed);
            crate::trace!("captured {} id={id} {} bytes", kind.as_str(), bytes.len());
            drop(store);
            crate::tray::sync_async(state);
        }
        Ok(Ingest::Duplicate(_)) => {
            let _ = hash;
        }
        Ok(Ingest::Skipped(reason)) => {
            state.watcher.dropped.fetch_add(1, Ordering::Relaxed);
            crate::trace!("capture skipped: {reason}");
        }
        Err(err) => {
            state.watcher.dropped.fetch_add(1, Ordering::Relaxed);
            log::warn!("capture store failed: {err}");
        }
    }
}

fn apply_copy(
    state: &Arc<AppState>,
    clipboard: &mut arboard::Clipboard,
    cmd: &CopyCmd,
) -> Result<(), String> {
    let result = match cmd.mime.as_str() {
        "image/png" | "image/jpeg" => set_image(clipboard, &cmd.bytes),
        _ => clipboard
            .set_text(String::from_utf8_lossy(&cmd.bytes).into_owned())
            .map_err(|e| e.to_string()),
    };
    if result.is_ok() {
        *state.ignore.lock().unwrap() =
            Some((cmd.hash.clone(), Instant::now() + Duration::from_secs(2)));
        crate::trace!("replayed {} ({})", &cmd.hash[..12], cmd.mime);
    }
    result
}

fn set_image(clipboard: &mut arboard::Clipboard, bytes: &[u8]) -> Result<(), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: Cow::Owned(rgba.into_raw()),
        })
        .map_err(|e| e.to_string())
}

fn encode_png(image: &arboard::ImageData<'_>) -> Option<Vec<u8>> {
    let expected = image.width.checked_mul(image.height)?.checked_mul(4)?;
    if image.bytes.len() != expected {
        log::warn!(
            "clipboard image has {} bytes, expected {expected}",
            image.bytes.len()
        );
        return None;
    }
    let buffer = image::RgbaImage::from_raw(
        image.width as u32,
        image.height as u32,
        image.bytes.to_vec(),
    )?;
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(buffer)
        .write_to(&mut png, image::ImageFormat::Png)
        .ok()?;
    Some(png.into_inner())
}

pub fn copy_item(state: &Arc<AppState>, id: i64) -> anyhow::Result<()> {
    let (bytes, mime, hash) = {
        let store = state.store.lock().unwrap();
        let item = store
            .get(id)?
            .ok_or_else(|| anyhow::anyhow!("item {id} no longer exists"))?;
        let bytes = match item.kind {
            Kind::Text => item
                .text
                .clone()
                .ok_or_else(|| anyhow::anyhow!("text item has no text"))?
                .into_bytes(),
            Kind::Image => {
                let path = item
                    .blob_path
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("image item has no blob"))?;
                std::fs::read(path)?
            }
        };
        (bytes, item.mime.clone(), item.hash.clone())
    };
    if bytes.is_empty() {
        anyhow::bail!("item is empty");
    }

    let (reply_tx, reply_rx) = mpsc::channel();
    let Some(tx) = state.copy_tx.lock().unwrap().clone() else {
        anyhow::bail!("clipboard thread is not running");
    };
    tx.send(CopyCmd {
        bytes,
        mime,
        hash,
        reply: reply_tx,
    })?;
    match reply_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => anyhow::bail!("clipboard copy failed: {err}"),
        Err(_) => anyhow::bail!("clipboard thread did not answer"),
    }
}
