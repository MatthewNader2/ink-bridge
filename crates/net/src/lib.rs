use anyhow::{Context, Result};
use ink_protocol::{Message, ProtocolError, read_frame, write_frame};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tracing::{debug, info, warn};

pub const DEFAULT_PORT: u16 = 47821;
const IO_TIMEOUT: Duration = Duration::from_secs(15);

/// Sends a single message to `addr` and awaits the peer's response frame.
pub fn send_once(addr: SocketAddr, msg: &Message) -> Result<Message> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .with_context(|| format!("failed to connect to {addr}"))?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;

    write_frame(&mut stream, msg)?;
    let reply = read_frame(&mut stream)?;
    Ok(reply)
}

/// Starts a blocking multi-threaded TCP server on `bind_addr`.
pub fn serve_tcp<F>(bind_addr: &str, handler: F) -> Result<()>
where
    F: Fn(SocketAddr, Message) -> Message + Send + Sync + 'static,
{
    let listener =
        TcpListener::bind(bind_addr).with_context(|| format!("failed to bind {bind_addr}"))?;
    info!(addr = %listener.local_addr()?, "LAN listener active");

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
    F: Fn(SocketAddr, Message) -> Message,
{
    let peer = stream.peer_addr()?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    debug!(%peer, "peer connected");

    loop {
        match read_frame(&mut stream) {
            Ok(msg) => {
                let reply = handler(peer, msg);
                write_frame(&mut stream, &reply)?;
            }
            Err(ProtocolError::Io(e))
                if matches!(
                    e.kind(),
                    ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset
                ) =>
            {
                debug!(%peer, "peer disconnected cleanly");
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
    }
}
