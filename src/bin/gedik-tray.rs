//! Windows'ta konsol penceresi açmadan tepsi simgesini başlatan program.
#![cfg_attr(windows, windows_subsystem = "windows")]

use gedik::app::App;
use gedik::platform::run_tray;
use std::process::ExitCode;

/// Tepsi simgesini açar.
fn main() -> ExitCode {
    let autostart = std::env::args().any(|argument| argument == "--autostart");
    match run_tray(App::installed(), autostart) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
