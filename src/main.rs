//! Gedik programının başlangıç noktası.

use clap::Parser;
use gedik::cli::{Cli, run};
use std::process::ExitCode;

/// Komutu okur, çalıştırır ve hatayı terminale yazar.
fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hata: {error}");
            ExitCode::FAILURE
        }
    }
}
