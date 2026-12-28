//! Gedik programının başlangıç noktası.

use clap::Parser;
use gedik::cli::{Cli, run};
use std::process::ExitCode;

/// Komutu okur, çalıştırır ve hatayı terminale yazar.
#[tokio::main]
async fn main() -> ExitCode {
    match run(Cli::parse()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hata: {error}");
            ExitCode::FAILURE
        }
    }
}
