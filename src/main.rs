#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod archive;
mod dialogs;
mod ops;
mod cli;
mod config;
mod fonts;
mod platform;
mod shell_integration;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let launch = cli::parse(&args);
    if let cli::Launch::Console(code) = launch {
        std::process::exit(code);
    }
    app::run(launch)
}
