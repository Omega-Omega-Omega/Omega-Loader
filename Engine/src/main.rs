// Native helper for Omega Loader. No webview, listener, filesystem or network IPC.
// JSON lines on the two inherited pipes are the only interface to the macOS UI.
#[cfg(not(target_os = "macos"))]
compile_error!("Omega Loader is available only on macOS.");

mod account;
mod device;
mod error;
#[cfg(feature = "local-xcode")]
mod local;
mod pairing;
mod sideload;

use error::Failure;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

pub fn send(event: Value) -> Result<(), Failure> {
    let mut output = io::stdout().lock();
    writeln!(output, "{event}")
        .and_then(|_| output.flush())
        .map_err(|_| Failure::Stopped)
}

pub fn local_stage(_stage: &str) {
    #[cfg(feature = "local-xcode")]
    let _ = send(json!({"event": "stage", "stage": _stage}));
}

pub fn receive<T: serde::de::DeserializeOwned>() -> Result<T, Failure> {
    let mut line = String::new();
    let len = io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|_| Failure::Stopped)?;
    if len == 0 || len > 16384 {
        return Err(Failure::Stopped);
    }
    serde_json::from_str(&line).map_err(|_| Failure::Stopped)
}

#[tokio::main]
async fn main() {
    // Never forward underlying diagnostics or account, certificate, or pairing material.
    std::panic::set_hook(Box::new(|_| {}));
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let result = match std::env::args()
        .collect::<Vec<_>>()
        .get(1..)
        .unwrap_or_default()
    {
        #[cfg(feature = "local-xcode")]
        [mode] if mode == "local-check" => local::check(),
        #[cfg(feature = "local-xcode")]
        [mode, rest @ ..]
            if matches!(
                mode.as_str(),
                "local-install" | "local-pair" | "local-update"
            ) && rest.len() <= 1 =>
        {
            local::install(rest.first(), mode).await
        }
        [mode] if !cfg!(feature = "local-xcode") && mode == "check" => sideload::inspect(),
        [mode] if mode == "devices" => device::list().await,
        [mode] if !cfg!(feature = "local-xcode") && mode == "preflight" => {
            match receive::<String>() {
                Ok(token) => device::check(&token).await,
                Err(error) => Err(error),
            }
        }
        [mode] if !cfg!(feature = "local-xcode") && mode == "install" => sideload::install().await,
        _ => Err(Failure::Stopped),
    };
    if let Err(error) = result {
        let _ = send(json!({"event":"error", "reason":error}));
        std::process::exit(1);
    }
}
