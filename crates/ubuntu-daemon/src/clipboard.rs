use anyhow::{Context, Result, bail};
use std::io::Write;
use std::process::{Command, Stdio};
use tracing::debug;

pub trait ClipboardBackend {
    fn set_png(&self, png_bytes: &[u8]) -> Result<()>;
    #[allow(dead_code)]
    fn set_text(&self, text: &str) -> Result<()>;
}

pub struct WaylandClipboard;

impl WaylandClipboard {
    fn run_wl_copy(mime: &str, payload: &[u8]) -> Result<()> {
        let mut child = Command::new("wl-copy")
            .args(["--type", mime])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("failed to spawn wl-copy (install with: sudo apt install wl-clipboard)")?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(payload)
                .context("failed to pipe bytes to wl-copy")?;
        }

        let status = child.wait().context("failed waiting for wl-copy")?;
        if !status.success() {
            bail!("wl-copy exited with status {status}");
        }

        debug!(mime, bytes = payload.len(), "clipboard updated via wl-copy");
        Ok(())
    }
}

impl ClipboardBackend for WaylandClipboard {
    fn set_png(&self, png_bytes: &[u8]) -> Result<()> {
        Self::run_wl_copy("image/png", png_bytes)
    }

    #[allow(dead_code)]
    fn set_text(&self, text: &str) -> Result<()> {
        Self::run_wl_copy("text/plain;charset=utf-8", text.as_bytes())
    }
}
