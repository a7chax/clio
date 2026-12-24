use clio_core::paths::Paths;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub op: String,
    #[serde(default)]
    pub arg: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub id: u64,
    pub ok: bool,
    #[serde(default)]
    pub data: Option<serde_json::Value>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StatusPayload {
    pub items: i64,
    pub pinned: i64,
    pub bytes: i64,
    pub paused: bool,
    pub watcher_alive: bool,
    pub watcher_error: Option<String>,
    pub protocol: String,
    pub dropped: u64,
    pub captures: u64,
    pub last_capture_at: i64,
    pub last_capture_kind: String,
    pub db_path: String,
    pub config_path: String,
    pub socket: String,
}

pub fn send(
    op: &str,
    arg: Option<String>,
    token: Option<String>,
) -> anyhow::Result<serde_json::Value> {
    let paths = Paths::resolve();
    let mut stream = UnixStream::connect(&paths.socket)
        .map_err(|e| anyhow::anyhow!("daemon not running at {}: {e}", paths.socket.display()))?;
    stream.set_read_timeout(Some(Duration::from_secs(4)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;

    let request = Request {
        id: 1,
        op: op.to_string(),
        arg,
        token,
    };
    let line = serde_json::to_string(&request)?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut response_line = String::new();
    reader.read_line(&mut response_line)?;
    if response_line.trim().is_empty() {
        anyhow::bail!("daemon closed the connection without a response");
    }
    let response: Response = serde_json::from_str(response_line.trim())?;
    if response.ok {
        Ok(response.data.unwrap_or(serde_json::Value::Null))
    } else {
        anyhow::bail!(response
            .error
            .unwrap_or_else(|| "unknown daemon error".into()))
    }
}

pub fn simple(op: &str) -> anyhow::Result<()> {
    send(op, None, None).map(|_| ())
}

pub fn status() -> anyhow::Result<StatusPayload> {
    let value = send("status", None, None)?;
    Ok(serde_json::from_value(value)?)
}

/// The `.app` directory that contains `exe`, if it is a bundle's main executable.
#[cfg(target_os = "macos")]
pub fn app_bundle(exe: &std::path::Path) -> Option<&std::path::Path> {
    let macos = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS"))?;
    let app = macos.parent()?.parent()?;
    app.extension()
        .is_some_and(|ext| ext == "app")
        .then_some(app)
}

pub fn start() -> anyhow::Result<()> {
    if send("status", None, None).is_ok() {
        println!("clio is already running");
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let mut command = std::process::Command::new(&exe);
    command.arg("daemon");
    #[cfg(target_os = "macos")]
    command.env(crate::macos::MEMORY_SETTING, "1");
    // Launched through its bundle, clio asks for clipboard access as itself, not as the terminal.
    #[cfg(target_os = "macos")]
    if let Some(app) = app_bundle(&exe.canonicalize()?) {
        command = std::process::Command::new("open");
        command.arg("-g").arg(app);
    }
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;

    let mut last = None;
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(50));
        match send("status", None, None) {
            Ok(_) => {
                println!("clio started");
                return Ok(());
            }
            Err(err) => last = Some(err),
        }
    }
    anyhow::bail!(
        "daemon did not start: {}",
        last.map(|e| e.to_string())
            .unwrap_or_else(|| "no response".into())
    )
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::app_bundle;
    use std::path::Path;

    #[test]
    fn app_bundle_is_found_only_from_its_executable() {
        let exe = Path::new("/Users/me/Applications/Clio.app/Contents/MacOS/clio");
        assert_eq!(
            app_bundle(exe),
            Some(Path::new("/Users/me/Applications/Clio.app"))
        );
        assert_eq!(app_bundle(Path::new("/Users/me/.local/bin/clio")), None);
        assert_eq!(app_bundle(Path::new("clio")), None);
    }
}
