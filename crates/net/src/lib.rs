use anyhow::{Context, Result, bail};
use ink_protocol::{
    DiscoveryReply, Message, PROTOCOL_VERSION, ProtocolError, decode_discovery, encode_discovery,
    read_frame, write_frame,
};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

pub const DEFAULT_PORT: u16 = 47821;
pub const DISCOVERY_PORT: u16 = 47822;
pub const DISCOVERY_MAGIC: &[u8] = b"INK_BRIDGE_DISCOVER_V1";
const IO_TIMEOUT: Duration = Duration::from_secs(15);

/// Background UDP responder so the Surface auto-discovers Ubuntu on the LAN.
pub fn spawn_discovery_responder(host_name: String, tcp_port: u16) -> Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT))
        .with_context(|| format!("failed to bind UDP discovery port {DISCOVERY_PORT}"))?;
    let reply_bytes = encode_discovery(&DiscoveryReply {
        host_name,
        tcp_port,
        protocol_version: PROTOCOL_VERSION,
    })?;

    thread::spawn(move || {
        info!(port = DISCOVERY_PORT, "UDP LAN discovery responder active");
        let mut buf = [0u8; 64];
        loop {
            match socket.recv_from(&mut buf) {
                Ok((n, src)) if &buf[..n] == DISCOVERY_MAGIC => {
                    debug!(%src, "answered LAN discovery probe");
                    let _ = socket.send_to(&reply_bytes, src);
                }
                Ok(_) => {}
                Err(e) => warn!(error = %e, "UDP discovery recv error"),
            }
        }
    });
    Ok(())
}

/// Broadcasts a discovery probe on the LAN (and loopback) and returns found hosts.
pub fn discover_hosts(timeout: Duration) -> Result<Vec<(SocketAddr, DiscoveryReply)>> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;

    let _ = socket.send_to(DISCOVERY_MAGIC, ("255.255.255.255", DISCOVERY_PORT));
    let _ = socket.send_to(DISCOVERY_MAGIC, ("127.0.0.1", DISCOVERY_PORT));

    let mut found = Vec::new();
    let mut seen_ips: Vec<IpAddr> = Vec::new();
    let mut buf = [0u8; 512];
    let deadline = Instant::now() + timeout;

    while Instant::now() < deadline {
        match socket.recv_from(&mut buf) {
            Ok((n, src)) => {
                if let Ok(reply) = decode_discovery(&buf[..n])
                    && !seen_ips.contains(&src.ip())
                {
                    seen_ips.push(src.ip());
                    found.push((SocketAddr::new(src.ip(), reply.tcp_port), reply));
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::ConnectionReset
                ) || e.raw_os_error() == Some(10054) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(found)
}

pub fn pair_with_host(addr: SocketAddr, device_name: &str, pin: &str) -> Result<String> {
    let mut stream = connect(addr)?;
    write_frame(
        &mut stream,
        &Message::PairRequest {
            device_name: device_name.into(),
            pin: pin.into(),
        },
    )?;
    match read_frame(&mut stream)? {
        Message::PairResponse {
            ok: true,
            auth_token: Some(token),
            ..
        } => Ok(token),
        Message::PairResponse { error, .. } => {
            bail!("pairing rejected: {}", error.unwrap_or_default())
        }
        other => bail!("unexpected pairing reply: {other:?}"),
    }
}

pub fn send_authenticated(
    addr: SocketAddr,
    device_name: &str,
    auth_token: &str,
    msg: &Message,
) -> Result<Message> {
    let mut stream = connect(addr)?;
    write_frame(
        &mut stream,
        &Message::Hello {
            device_name: device_name.into(),
            protocol_version: PROTOCOL_VERSION,
            auth_token: auth_token.into(),
        },
    )?;
    match read_frame(&mut stream)? {
        Message::Ack { ok: true, .. } => {}
        Message::Ack { error, .. } => bail!("auth failed: {}", error.unwrap_or_default()),
        other => bail!("unexpected hello reply: {other:?}"),
    }
    write_frame(&mut stream, msg)?;
    Ok(read_frame(&mut stream)?)
}

fn connect(addr: SocketAddr) -> Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .with_context(|| format!("failed to connect to {addr}"))?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    Ok(stream)
}

pub fn serve_tcp<F>(bind_addr: &str, handler: F) -> Result<()>
where
    F: Fn(SocketAddr, &mut bool, Message) -> Message + Send + Sync + 'static,
{
    let listener =
        TcpListener::bind(bind_addr).with_context(|| format!("failed to bind {bind_addr}"))?;
    info!(addr = %listener.local_addr()?, "LAN TCP listener active");

    let handler = Arc::new(handler);
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let handler = Arc::clone(&handler);
                thread::spawn(move || {
                    if let Err(err) = handle_client(stream, handler.as_ref()) {
                        warn!(error = %err, "client session ended with error");
                    }
                });
            }
            Err(err) => warn!(error = %err, "failed to accept TCP connection"),
        }
    }
    Ok(())
}

fn handle_client<F>(mut stream: TcpStream, handler: &F) -> Result<()>
where
    F: Fn(SocketAddr, &mut bool, Message) -> Message,
{
    let peer = stream.peer_addr()?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;

    let mut authenticated = false;
    loop {
        match read_frame(&mut stream) {
            Ok(msg) => {
                let reply = handler(peer, &mut authenticated, msg);
                write_frame(&mut stream, &reply)?;
            }
            Err(ProtocolError::Io(e))
                if matches!(
                    e.kind(),
                    ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset
                ) =>
            {
                debug!(%peer, "peer disconnected");
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
    }
}
