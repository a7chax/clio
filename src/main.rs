#[macro_use]
mod macros;

mod autostart;
mod capture;
mod cli;
mod daemon;
mod ipc;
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
