use crate::autostart;
use crate::ipc;
use clap::{Parser, Subcommand, ValueEnum};
use clio_core::config::Config;
use clio_core::paths::Paths;
use serde_json::Value;

#[derive(Parser, Debug)]
#[command(
    name = "clio",
    version,
    about = "Local clipboard history for the GNOME tray and the macOS menu bar"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum AutostartAction {
    On,
    Off,
    Status,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Run the resident capture process (foreground).
    Daemon,
    /// Start the resident process in the background if it is not running.
    Start,
    /// Print process and history health.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Stop recording new clipboard items.
    Pause,
    /// Resume recording.
    Resume,
    /// Delete one history item.
    Delete { id: i64 },
    /// Copy one history item back to the clipboard.
    Copy { id: i64 },
    /// Pin one history item so cleanup keeps it.
    Pin { id: i64 },
    /// Unpin one history item.
    Unpin { id: i64 },
    /// Delete all history items.
    Clear,
    /// Stop the resident process.
    Quit,
    /// Print storage and configuration paths.
    Path,
    /// Enable, disable, or report login autostart.
    Autostart {
        #[arg(value_enum)]
        action: AutostartAction,
    },
    /// List recent history rows.
    List {
        #[arg(long, default_value = "")]
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
}

pub fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        // Opening Clio.app runs the binary without arguments.
        #[cfg(target_os = "macos")]
        None if ipc::app_bundle(&std::env::current_exe()?).is_some() => crate::daemon::run(),
        None => {
            use clap::CommandFactory;
            Cli::command().print_help()?;
            println!();
            Ok(())
        }
        Some(Command::Daemon) => crate::daemon::run(),
        Some(Command::Start) => ipc::start(),
        Some(Command::Status { json }) => {
            let payload = ipc::status()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                println!(
                    "clio {} | items {} ({} pinned, {}) | {} | watcher {} | last {} {}",
                    env!("CARGO_PKG_VERSION"),
                    payload.items,
                    payload.pinned,
                    human_bytes(payload.bytes as u64),
                    if payload.paused {
                        "paused"
                    } else {
                        "recording"
                    },
                    if payload.watcher_alive {
                        "alive"
                    } else {
                        "down"
                    },
                    payload.last_capture_at,
                    payload.last_capture_kind
                );
                println!("db:     {}", payload.db_path);
                println!("config: {}", payload.config_path);
                println!("socket: {}", payload.socket);
                if let Some(err) = payload.watcher_error {
                    println!("watcher error: {err}");
                }
            }
            Ok(())
        }
        Some(Command::Pause) => {
            ipc::simple("pause")?;
            println!("capture paused");
            Ok(())
        }
        Some(Command::Resume) => {
            ipc::simple("resume")?;
            println!("capture resumed");
            Ok(())
        }
        Some(Command::Delete { id }) => {
            let data = ipc::send("delete", Some(id.to_string()), None)?;
            println!("deleted: {data}");
            Ok(())
        }
        Some(Command::Copy { id }) => {
            ipc::send("copy", Some(id.to_string()), None)?;
            println!("copied item {id}");
            Ok(())
        }
        Some(Command::Pin { id }) => {
            ipc::send("pin", Some(id.to_string()), None)?;
            println!("pinned item {id}");
            Ok(())
        }
        Some(Command::Unpin { id }) => {
            ipc::send("unpin", Some(id.to_string()), None)?;
            println!("unpinned item {id}");
            Ok(())
        }
        Some(Command::Clear) => {
            let data = ipc::send("clear", None, None)?;
            println!("removed {data} items");
            Ok(())
        }
        Some(Command::Quit) => {
            ipc::simple("quit")?;
            Ok(())
        }
        Some(Command::Autostart { action }) => {
            let paths = Paths::resolve();
            match action {
                AutostartAction::Status => {
                    println!(
                        "autostart: {} ({})",
                        if autostart::is_enabled(&paths.autostart_file) {
                            "enabled"
                        } else {
                            "disabled"
                        },
                        paths.autostart_file.display()
                    );
                }
                AutostartAction::On => {
                    let exe = std::env::current_exe()?;
                    autostart::set_enabled(&paths.autostart_file, &exe, true)?;
                    println!("autostart enabled: {}", paths.autostart_file.display());
                }
                AutostartAction::Off => {
                    let exe = std::env::current_exe()?;
                    autostart::set_enabled(&paths.autostart_file, &exe, false)?;
                    println!("autostart disabled");
                }
            }
            Ok(())
        }
        Some(Command::Path) => {
            let paths = Paths::resolve();
            println!("config: {}", paths.config_file.display());
            println!("db:     {}", paths.db_file.display());
            println!("blobs:  {}", paths.blobs_dir.display());
            println!("socket: {}", paths.socket.display());
            println!("log:    {}", paths.log_file.display());
            println!("autostart: {}", paths.autostart_file.display());
            Ok(())
        }
        Some(Command::List { query, limit, json }) => {
            let value = ipc::send("list", Some(format!("{limit}\u{1f}{query}")), None)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_list(&value);
            }
            Ok(())
        }
    }
}

fn print_list(value: &Value) {
    let Some(items) = value.as_array() else {
        println!("{value}");
        return;
    };
    for item in items {
        let id = item.get("id").and_then(Value::as_i64).unwrap_or(0);
        let kind = item.get("kind").and_then(Value::as_str).unwrap_or("?");
        let pinned = item.get("pinned").and_then(Value::as_bool).unwrap_or(false);
        let preview = item.get("preview").and_then(Value::as_str).unwrap_or("");
        println!(
            "{id:>6}  {:<5}  {:<3}  {preview}",
            kind,
            if pinned { "pin" } else { "" }
        );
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

pub fn ensure_config(paths: &Paths) -> anyhow::Result<Config> {
    paths.ensure()?;
    Config::default().write_default(&paths.config_file)?;
    let (config, warnings) = Config::load(&paths.config_file);
    for warning in warnings {
        eprintln!("clio: {warning}");
        log::warn!("{warning}");
    }
    Ok(config)
}

pub fn open_settings(paths: &Paths) -> anyhow::Result<()> {
    ensure_config(paths)?;
    #[cfg(target_os = "macos")]
    if let Err(err) = Config::add_hotkey(&paths.config_file) {
        log::warn!("shortcut not added to the settings file: {err}");
    }
    open_in_editor(&paths.config_file)
}

#[cfg(target_os = "macos")]
fn open_in_editor(file: &std::path::Path) -> anyhow::Result<()> {
    let status = std::process::Command::new("open")
        .arg("-t")
        .arg(file)
        // The editor would inherit clio's own memory setting.
        .env_remove(crate::macos::MEMORY_SETTING)
        .status()?;
    anyhow::ensure!(status.success(), "could not open {}", file.display());
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn open_in_editor(file: &std::path::Path) -> anyhow::Result<()> {
    let status = std::process::Command::new("xdg-open").arg(file).status();
    if status.map(|s| s.success()).unwrap_or(false) {
        return Ok(());
    }
    std::process::Command::new("gio")
        .arg("open")
        .arg(file)
        .status()?;
    Ok(())
}

pub fn toggle_autostart(paths: &Paths) -> anyhow::Result<bool> {
    let enabled = !autostart::is_enabled(&paths.autostart_file);
    let exe = std::env::current_exe()?;
    autostart::set_enabled(&paths.autostart_file, &exe, enabled)?;
    Ok(enabled)
}
