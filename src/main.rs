#[macro_use]
mod macros;

mod autostart;
mod capture;
mod cli;
mod daemon;
#[cfg(not(target_os = "macos"))]
mod extension;
mod ipc;
#[cfg(target_os = "macos")]
mod macos;
mod tray;

use clap::Parser;
use cli::Cli;

fn main() {
    let cli = Cli::parse();
    if let Err(err) = cli::run(cli) {
        eprintln!("clio: {err:#}");
        std::process::exit(1);
    }
}
