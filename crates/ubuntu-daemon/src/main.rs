mod clipboard;
mod render;

use anyhow::Result;
use clipboard::{ClipboardBackend, WaylandClipboard};
use ink_protocol::{Message, PROTOCOL_VERSION, Stroke, StrokePoint, ToolKind};
use std::env;
use std::net::SocketAddr;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

fn handle_message(peer: SocketAddr, msg: Message) -> Message {
    let clip = WaylandClipboard;

    match msg {
        Message::Hello {
            device_name,
            protocol_version,
        } => {
            info!(%peer, %device_name, protocol_version, "handshake received");
            Message::Hello {
                device_name: "ubuntu-host".into(),
                protocol_version: PROTOCOL_VERSION,
            }
        }
        Message::PushPng {
            request_id,
            width,
            height,
            png_bytes,
        } => {
            info!(%peer, request_id, width, height, bytes = png_bytes.len(), "received PNG");
            match clip.set_png(&png_bytes) {
                Ok(()) => Message::Ack {
                    request_id,
                    ok: true,
                    error: None,
                },
                Err(e) => {
                    error!(error = %e, "clipboard write failed");
                    Message::Ack {
                        request_id,
                        ok: false,
                        error: Some(e.to_string()),
                    }
                }
            }
        }
        Message::PushVectors {
            request_id,
            bounds,
            strokes,
            ..
        } => {
            info!(%peer, request_id, stroke_count = strokes.len(), "rendering vector batch");
            match render::render_strokes_to_png(&strokes, Some(bounds), 2.0)
                .and_then(|(w, h, png)| {
                    info!(w, h, bytes = png.len(), "rendered PNG -> clipboard");
                    clip.set_png(&png)
                }) {
                Ok(()) => Message::Ack {
                    request_id,
                    ok: true,
                    error: None,
                },
                Err(e) => {
                    error!(error = %e, "render/clipboard failed");
                    Message::Ack {
                        request_id,
                        ok: false,
                        error: Some(e.to_string()),
                    }
                }
            }
        }
        Message::Ping => Message::Pong,
        other => {
            info!(%peer, ?other, "unhandled message");
            Message::Ack {
                request_id: 0,
                ok: false,
                error: Some("unsupported message".into()),
            }
        }
    }
}

/// Generates a synthetic cursive wave + dot, renders via ink-engine + tiny-skia, and copies to clipboard.
fn run_demo() -> Result<()> {
    let mut wave = Vec::new();
    for i in 0..40 {
        let t = i as f32 / 39.0;
        let x = 20.0 + t * 280.0;
        let y = 70.0 + (t * std::f32::consts::TAU * 1.5).sin() * 35.0;
        let pressure = 0.25 + 0.75 * (t * std::f32::consts::PI).sin();
        wave.push(StrokePoint {
            x,
            y,
            pressure,
            dt_ms: i * 12,
        });
    }

    let strokes = vec![
        Stroke {
            id: 1,
            tool: ToolKind::Pen,
            color: [20, 24, 35, 255],
            base_width: 5.0,
            points: wave,
        },
        Stroke {
            id: 2,
            tool: ToolKind::Pen,
            color: [200, 40, 40, 255],
            base_width: 8.0,
            points: vec![StrokePoint {
                x: 160.0,
                y: 25.0,
                pressure: 0.9,
                dt_ms: 0,
            }],
        },
    ];

    let (w, h, png) = render::render_strokes_to_png(&strokes, None, 2.0)?;
    WaylandClipboard.set_png(&png)?;
    info!(w, h, bytes = png.len(), "demo PNG copied to Wayland clipboard — try Ctrl+V!");
    Ok(())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = env::args().collect();
    if args.get(1).map(String::as_str) == Some("--demo") {
        return run_demo();
    }

    let bind = format!("0.0.0.0:{}", ink_net::DEFAULT_PORT);
    ink_net::serve_tcp(&bind, handle_message)
}
