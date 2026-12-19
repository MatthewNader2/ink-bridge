mod auth;
mod clipboard;
mod render;

use anyhow::{Result, bail};
use auth::AuthStore;
use clipboard::{ClipboardBackend, WaylandClipboard};
use ink_protocol::{Message, PROTOCOL_VERSION, Rect, Stroke, StrokePoint, ToolKind};
use std::env;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

fn handle_message(
    auth: &AuthStore,
    peer: SocketAddr,
    authenticated: &mut bool,
    msg: Message,
) -> Message {
    let clip = WaylandClipboard;

    match msg {
        Message::PairRequest { device_name, pin } => {
            info!(%peer, %device_name, "pairing attempt");
            match auth.try_pair(&pin) {
                Ok(Some(token)) => {
                    info!(%peer, %device_name, "device paired successfully");
                    *authenticated = true;
                    Message::PairResponse {
                        ok: true,
                        auth_token: Some(token),
                        error: None,
                    }
                }
                Ok(None) => {
                    warn!(%peer, %device_name, "invalid pairing PIN");
                    Message::PairResponse {
                        ok: false,
                        auth_token: None,
                        error: Some("invalid PIN or pairing disabled".into()),
                    }
                }
                Err(e) => Message::PairResponse {
                    ok: false,
                    auth_token: None,
                    error: Some(e.to_string()),
                },
            }
        }
        Message::Hello {
            device_name,
            protocol_version,
            auth_token,
        } => {
            if protocol_version != PROTOCOL_VERSION {
                return Message::Ack {
                    request_id: 0,
                    ok: false,
                    error: Some(format!("protocol mismatch: {protocol_version}")),
                };
            }
            if auth.verify_token(&auth_token) {
                *authenticated = true;
                info!(%peer, %device_name, "authenticated session");
                Message::Ack {
                    request_id: 0,
                    ok: true,
                    error: None,
                }
            } else {
                warn!(%peer, %device_name, "rejected unauthorized device");
                Message::Ack {
                    request_id: 0,
                    ok: false,
                    error: Some("unauthorized".into()),
                }
            }
        }
        Message::Ping => Message::Pong,
        _ if !*authenticated => {
            warn!(%peer, "blocked unauthenticated payload");
            Message::Ack {
                request_id: 0,
                ok: false,
                error: Some("must authenticate with Hello first".into()),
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
                Ok(()) => Message::Ack { request_id, ok: true, error: None },
                Err(e) => {
                    error!(error = %e, "clipboard write failed");
                    Message::Ack { request_id, ok: false, error: Some(e.to_string()) }
                }
            }
        }
        Message::PushVectors {
            request_id,
            bounds,
            strokes,
            ..
        } => {
            info!(%peer, request_id, count = strokes.len(), "rendering incoming vectors");
            match render::render_strokes_to_png(&strokes, Some(bounds), 2.0)
                .and_then(|(w, h, png)| {
                    info!(w, h, bytes = png.len(), "rendered PNG -> Wayland clipboard");
                    clip.set_png(&png)
                }) {
                Ok(()) => Message::Ack { request_id, ok: true, error: None },
                Err(e) => {
                    error!(error = %e, "render/clipboard failed");
                    Message::Ack { request_id, ok: false, error: Some(e.to_string()) }
                }
            }
        }
        other => {
            warn!(%peer, ?other, "unhandled message");
            Message::Ack {
                request_id: 0,
                ok: false,
                error: Some("unsupported message".into()),
            }
        }
    }
}

fn demo_strokes() -> Vec<Stroke> {
    let mut wave = Vec::new();
    for i in 0..40 {
        let t = i as f32 / 39.0;
        let x = 20.0 + t * 280.0;
        let y = 70.0 + (t * std::f32::consts::TAU * 1.5).sin() * 35.0;
        let pressure = 0.25 + 0.75 * (t * std::f32::consts::PI).sin();
        wave.push(StrokePoint { x, y, pressure, dt_ms: i * 12 });
    }
    vec![Stroke {
        id: 1,
        tool: ToolKind::Pen,
        color: [20, 24, 35, 255],
        base_width: 5.0,
        points: wave,
    }]
}

fn run_mock_surface(pin: &str) -> Result<()> {
    info!("probing LAN for ink-ubuntu-daemon...");
    let hosts = ink_net::discover_hosts(Duration::from_secs(2))?;
    let Some((addr, reply)) = hosts.first() else {
        bail!("no ink-bridge host found on LAN/localhost");
    };
    info!(%addr, host = %reply.host_name, "discovered host — pairing...");

    let token = ink_net::pair_with_host(*addr, "surface-mock", pin)?;
    info!("paired! sending vector strokes over TCP...");

    let msg = Message::PushVectors {
        request_id: 1,
        bounds: Rect { x: 0.0, y: 0.0, width: 320.0, height: 140.0 },
        strip_background: true,
        strokes: demo_strokes(),
    };
    let ack = ink_net::send_authenticated(*addr, "surface-mock", &token, &msg)?;
    info!(?ack, "received ACK from Ubuntu daemon — try Ctrl+V!");
    Ok(())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = env::args().collect();
    if args.get(1).map(String::as_str) == Some("--mock-surface") {
        let pin = args.get(2).map(String::as_str).unwrap_or("");
        return run_mock_surface(pin);
    }

    let enable_pairing = args.iter().any(|a| a == "--pair");
    let auth = Arc::new(AuthStore::load(enable_pairing)?);
    if let Some(pin) = auth.active_pin() {
        info!(%pin, "=== PAIRING ENABLED — enter this 6-digit PIN on Surface ===");
    }

    let host_name = std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "ubuntu-host".into());
    ink_net::spawn_discovery_responder(host_name, ink_net::DEFAULT_PORT)?;

    let bind = format!("0.0.0.0:{}", ink_net::DEFAULT_PORT);
    ink_net::serve_tcp(&bind, move |peer, authed, msg| {
        handle_message(&auth, peer, authed, msg)
    })
}
