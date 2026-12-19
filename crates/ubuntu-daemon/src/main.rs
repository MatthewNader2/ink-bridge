mod clipboard;

use anyhow::Result;
use clipboard::{ClipboardBackend, WaylandClipboard};
use std::env;
use std::fs;
use tracing::info;
use tracing_subscriber::EnvFilter;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let clip = WaylandClipboard;
    let args: Vec<String> = env::args().collect();

    if let Some(path) = args.get(1).filter(|a| *a == "--test-png").and_then(|_| args.get(2)) {
        let bytes = fs::read(path)?;
        clip.set_png(&bytes)?;
        info!(path, bytes = bytes.len(), "injected PNG into Wayland clipboard");
        return Ok(());
    }

    info!("ink-ubuntu-daemon ready (protocol v{})", ink_protocol::PROTOCOL_VERSION);
    Ok(())
}
