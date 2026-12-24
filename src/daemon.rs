use crate::ipc::{Request, Response, StatusPayload};
use clio_core::paths::Paths;
use clio_core::store::Store;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct WatcherHealth {
    pub alive: AtomicBool,
    pub dropped: AtomicU64,
    pub captures: AtomicU64,
    pub protocol: Mutex<String>,
    pub last_error: Mutex<Option<String>>,
}

impl Default for WatcherHealth {
    fn default() -> Self {
        Self {
            alive: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
            captures: AtomicU64::new(0),
            protocol: Mutex::new("unknown".into()),
            last_error: Mutex::new(None),
        }
    }
}

pub struct AppState {
    pub paths: Paths,
    pub store: Mutex<Store>,
    pub watcher: WatcherHealth,
    pub quit: AtomicBool,
    /// Set on resume, so that macOS capture skips what was copied while paused.
    pub resumed: AtomicBool,
    pub copy_tx: Mutex<Option<std::sync::mpsc::Sender<crate::capture::CopyCmd>>>,
    pub main_tx: Mutex<Option<std::sync::mpsc::Sender<crate::tray::MainCmd>>>,
}

impl AppState {
    pub fn new(paths: Paths, store: Store) -> Self {
        Self {
            paths,
            store: Mutex::new(store),
            watcher: WatcherHealth::default(),
            quit: AtomicBool::new(false),
            resumed: AtomicBool::new(false),
            copy_tx: Mutex::new(None),
            main_tx: Mutex::new(None),
        }
    }

    pub fn set_paused(&self, store: &mut Store, paused: bool) -> anyhow::Result<()> {
        if !paused && store.is_paused()? {
            self.resumed.store(true, Ordering::Relaxed);
        }
        store.set_paused(paused)
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn run() -> anyhow::Result<()> {
    let paths = Paths::resolve();
    paths.ensure()?;
    init_logging(&paths);

    let config = crate::cli::ensure_config(&paths)?;
    let store = Store::open(&paths, config)?;
    let state = Arc::new(AppState::new(paths.clone(), store));

    {
        let mut store = state.store.lock().unwrap();
        match store.sweep(now()) {
            Ok(n) if n > 0 => log::info!("expired {n} old items"),
            Ok(_) => {}
            Err(err) => log::warn!("retention sweep failed: {err}"),
        }
    }

    if paths.socket.exists() {
        if UnixStream::connect(&paths.socket).is_ok() {
            anyhow::bail!(
                "clio daemon is already running ({})",
                paths.socket.display()
            );
        }
        let _ = std::fs::remove_file(&paths.socket);
    }
    let listener = UnixListener::bind(&paths.socket)
        .map_err(|e| anyhow::anyhow!("bind {}: {e}", paths.socket.display()))?;
    let _ = std::fs::set_permissions(&paths.socket, std::fs::Permissions::from_mode(0o600));

    crate::capture::spawn(state.clone());

    let (main_tx, main_rx) = std::sync::mpsc::channel();
    *state.main_tx.lock().unwrap() = Some(main_tx);
    #[cfg(not(target_os = "macos"))]
    if let Err(err) = crate::tray::start(&state) {
        log::warn!("tray unavailable: {err}");
    }

    let ipc_state = state.clone();
    std::thread::Builder::new()
        .name("clio-ipc".into())
        .spawn(move || serve(listener, ipc_state))
        .expect("failed to spawn IPC thread");

    log::info!("clio daemon listening on {}", paths.socket.display());
    #[cfg(target_os = "macos")]
    crate::macos::run(state.clone(), main_rx)?;
    #[cfg(not(target_os = "macos"))]
    while let Ok(cmd) = main_rx.recv() {
        match cmd {
            crate::tray::MainCmd::Refresh => crate::tray::rebuild(&state),
            crate::tray::MainCmd::Quit => break,
        }
    }

    shutdown(&state);
    Ok(())
}

pub fn shutdown(state: &AppState) {
    state.quit.store(true, Ordering::Relaxed);
    let _ = std::fs::remove_file(&state.paths.socket);
    log::info!("clio daemon stopped");
}

fn init_logging(paths: &Paths) {
    if let Some(parent) = paths.log_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut builder = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,clio=info"),
    );
    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.log_file)
    {
        builder.target(env_logger::Target::Pipe(Box::new(file)));
    }
    let _ = builder.try_init();
}

fn serve(listener: UnixListener, state: Arc<AppState>) {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let state = state.clone();
                std::thread::spawn(move || {
                    if let Err(err) = handle_connection(stream, state) {
                        log::warn!("ipc request failed: {err}");
                    }
                });
            }
            Err(err) => log::warn!("ipc accept failed: {err}"),
        }
    }
}

fn handle_connection(mut stream: UnixStream, state: Arc<AppState>) -> anyhow::Result<()> {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if line.trim().is_empty() {
        return Ok(());
    }
    let request: Request = serde_json::from_str(line.trim())?;
    let response = handle_request(request, &state);
    let mut payload = serde_json::to_vec(&response)?;
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;
    Ok(())
}

fn handle_request(request: Request, state: &Arc<AppState>) -> Response {
    let id = request.id;
    let result: anyhow::Result<Value> = (|| match request.op.as_str() {
        "status" => Ok(serde_json::to_value(status_payload(state))?),
        "pause" | "resume" => {
            let paused = request.op == "pause";
            state.set_paused(&mut state.store.lock().unwrap(), paused)?;
            crate::tray::sync_async(state);
            Ok(json!(paused))
        }
        "copy" => {
            let item_id: i64 = request
                .arg
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("copy needs an id"))?
                .parse()?;
            crate::capture::copy_item(state, item_id)?;
            Ok(Value::Null)
        }
        "pin" | "unpin" => {
            let item_id: i64 = request
                .arg
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("pin needs an id"))?
                .parse()?;
            state
                .store
                .lock()
                .unwrap()
                .set_pinned(item_id, request.op == "pin")?;
            crate::tray::sync_async(state);
            Ok(Value::Null)
        }
        "delete" => {
            let item_id: i64 = request
                .arg
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("delete needs an id"))?
                .parse()?;
            let deleted = state.store.lock().unwrap().delete(item_id)?;
            crate::tray::sync_async(state);
            Ok(json!(deleted))
        }
        "clear" => {
            let removed = state.store.lock().unwrap().clear_all()?;
            crate::tray::sync_async(state);
            Ok(json!(removed))
        }
        "list" => {
            let arg = request.arg.unwrap_or_else(|| "20\u{1f}".into());
            let (limit, query) = arg.split_once('\u{1f}').unwrap_or(("20", ""));
            let limit: usize = limit.parse().unwrap_or(20);
            let rows = state.store.lock().unwrap().list(query, limit)?;
            let items: Vec<Value> = rows
                .iter()
                .map(|item| {
                    let preview = match item.kind {
                        clio_core::store::Kind::Text => item
                            .text
                            .as_deref()
                            .unwrap_or("")
                            .chars()
                            .take(100)
                            .collect(),
                        clio_core::store::Kind::Image => "[image]".to_string(),
                    };
                    json!({
                        "id": item.id,
                        "kind": item.kind.as_str(),
                        "mime": item.mime,
                        "pinned": item.pinned,
                        "bytes": item.bytes,
                        "created_at": item.created_at,
                        "last_seen": item.last_seen,
                        "preview": preview,
                    })
                })
                .collect();
            Ok(json!(items))
        }
        "quit" => {
            state.quit.store(true, Ordering::Relaxed);
            if let Some(tx) = state.main_tx.lock().unwrap().as_ref() {
                let _ = tx.send(crate::tray::MainCmd::Quit);
            }
            Ok(Value::Null)
        }
        other => anyhow::bail!("unknown operation {other}"),
    })();

    match result {
        Ok(data) => Response {
            id,
            ok: true,
            data: Some(data),
            error: None,
        },
        Err(err) => Response {
            id,
            ok: false,
            data: None,
            error: Some(format!("{err:#}")),
        },
    }
}

fn status_payload(state: &Arc<AppState>) -> StatusPayload {
    let stats = state.store.lock().unwrap().stats().unwrap_or_default();
    StatusPayload {
        items: stats.items,
        pinned: stats.pinned,
        bytes: stats.bytes,
        paused: stats.paused,
        watcher_alive: state.watcher.alive.load(Ordering::Relaxed),
        watcher_error: state.watcher.last_error.lock().unwrap().clone(),
        protocol: state.watcher.protocol.lock().unwrap().clone(),
        dropped: state.watcher.dropped.load(Ordering::Relaxed),
        captures: state.watcher.captures.load(Ordering::Relaxed),
        last_capture_at: stats.last_capture_at,
        last_capture_kind: stats.last_capture_kind,
        db_path: state.paths.db_file.display().to_string(),
        config_path: state.paths.config_file.display().to_string(),
        socket: state.paths.socket.display().to_string(),
    }
}
