use crate::daemon::AppState;
use clio_core::store::{make_thumbnail, Ingest, Kind};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(not(target_os = "macos"))]
#[path = "capture/linux.rs"]
mod backend;
#[cfg(target_os = "macos")]
#[path = "capture/macos.rs"]
mod backend;

use backend::Backend;

pub struct CopyCmd {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub hash: String,
    /// When the caller stops waiting. A later write could destroy something copied since.
    pub deadline: Instant,
    pub reply: mpsc::Sender<Result<(), String>>,
}

const POLL: Duration = Duration::from_millis(350);
const REPLAY_TIMEOUT: Duration = Duration::from_secs(3);

pub fn spawn(state: Arc<AppState>) {
    let (tx, rx) = mpsc::channel();
    *state.copy_tx.lock().unwrap() = Some(tx);
    std::thread::Builder::new()
        .name("clio-clipboard".into())
        .spawn(move || clipboard_loop(state, rx))
        .expect("failed to spawn clipboard thread");
}

fn clipboard_loop(state: Arc<AppState>, rx: mpsc::Receiver<CopyCmd>) {
    let mut backend = match connect(&state) {
        Some(backend) => backend,
        None => return,
    };
    state.watcher.alive.store(true, Ordering::Relaxed);
    *state.watcher.protocol.lock().unwrap() = backend::PROTOCOL.into();

    while !state.quit.load(Ordering::Relaxed) {
        match rx.recv_timeout(POLL) {
            Ok(cmd) if Instant::now() >= cmd.deadline => {
                crate::trace!("dropped an expired replay");
            }
            Ok(cmd) => {
                let result = backend.write(&cmd);
                if result.is_ok() {
                    crate::trace!("replayed {} ({})", &cmd.hash[..12], cmd.mime);
                }
                let _ = cmd.reply.send(result);
            }
            Err(RecvTimeoutError::Timeout) => backend.poll(&state),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    state.watcher.alive.store(false, Ordering::Relaxed);
    crate::trace!("clipboard thread stopped");
}

fn connect(state: &Arc<AppState>) -> Option<Backend> {
    let mut backoff = 1u64;
    while !state.quit.load(Ordering::Relaxed) {
        match Backend::new() {
            Ok(backend) => {
                state.watcher.alive.store(true, Ordering::Relaxed);
                *state.watcher.last_error.lock().unwrap() = None;
                return Some(backend);
            }
            Err(err) => {
                state.watcher.alive.store(false, Ordering::Relaxed);
                *state.watcher.last_error.lock().unwrap() = Some(err.clone());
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

fn ingest(state: &Arc<AppState>, kind: Kind, bytes: &[u8], mime: &str) {
    let now = crate::daemon::now();
    // Decoding a large image takes a while, and the menu needs the store to open and to search.
    let needs_thumbnail = kind == Kind::Image
        && (state.store.lock().unwrap())
            .needs_thumbnail(bytes)
            .unwrap_or(false);
    let thumbnail = needs_thumbnail
        .then(|| make_thumbnail(bytes).ok())
        .flatten();
    let mut store = state.store.lock().unwrap();
    // The user may have paused while the clipboard was being read.
    // If that cannot be told, do not store the item.
    if store.is_paused().unwrap_or(true) {
        return;
    }
    let result = match kind {
        Kind::Text => match std::str::from_utf8(bytes) {
            Ok(text) => store.ingest_text(text, mime, now),
            Err(_) => {
                state.watcher.dropped.fetch_add(1, Ordering::Relaxed);
                return;
            }
        },
        Kind::Image => store.ingest_image(bytes, thumbnail, mime, now),
    };
    match result {
        Ok(Ingest::Inserted(id)) => {
            state.watcher.captures.fetch_add(1, Ordering::Relaxed);
            crate::trace!("captured {} id={id} {} bytes", kind.as_str(), bytes.len());
            drop(store);
            crate::tray::sync_async(state);
        }
        Ok(Ingest::Duplicate(_)) => {
            drop(store);
            crate::tray::sync_async(state);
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
        deadline: Instant::now() + REPLAY_TIMEOUT,
        reply: reply_tx,
    })?;
    match reply_rx.recv_timeout(REPLAY_TIMEOUT) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => anyhow::bail!("clipboard copy failed: {err}"),
        Err(_) => anyhow::bail!("clipboard thread did not answer"),
    }
}
