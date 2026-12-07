//! `vyajena-bot`: runs a line script of commands against a vyajena2 server by
//! driving the device core (native-clients: A bot registers from an invite …;
//! A bot script can wait on and assert about events). It reads a script from a
//! file argument or stdin and exits non-zero on the first failure — a failed
//! `expect`, a `wait` timeout, or any core error — so a caller (CI) reads
//! success from the exit code.
//!
//! Usage:
//!   vyajena-bot <script-file>
//!   vyajena-bot -            # read the script from stdin
//!
//! See README.md for the command grammar and the throwaway-server workflow.

#![forbid(unsafe_code)]

use std::io::Read as _;
use std::process::ExitCode;

use anyhow::{Context, Result};

const USAGE: &str = "usage: vyajena-bot <script-file> | vyajena-bot -   (script on stdin)";

#[tokio::main]
async fn main() -> ExitCode {
    // Logging to stderr: ids, event kinds and sizes only, never content
    // (native-clients: Clients never store or log decrypted content). Default
    // off; `RUST_LOG=client=info` turns the core's tracing on.
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vyajena-bot: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some("-h" | "--help") = args.first().map(String::as_str) {
        println!("{USAGE}");
        return Ok(());
    }
    let script = match args.first().map(String::as_str) {
        None | Some("-") => {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .context("reading the script from stdin")?;
            text
        }
        Some(path) => {
            std::fs::read_to_string(path).with_context(|| format!("reading the script {path:?}"))?
        }
    };
    bot::script::run_script(&script)
        .await
        .map_err(anyhow::Error::new)?;
    Ok(())
}
