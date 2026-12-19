use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{Read, Write};

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub dt_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolKind {
    Pen,
    Highlighter,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub id: u64,
    pub tool: ToolKind,
    pub color: [u8; 4],
    pub base_width: f32,
    pub points: Vec<StrokePoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CanvasMode {
    Infinite,
    A4,
    Letter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperStyle {
    Blank,
    Ruled,
    Grid,
    DotGrid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryReply {
    pub host_name: String,
    pub tcp_port: u16,
    pub protocol_version: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    PairRequest {
        device_name: String,
        pin: String,
    },
    PairResponse {
        ok: bool,
        auth_token: Option<String>,
        error: Option<String>,
    },
    Hello {
        device_name: String,
        protocol_version: u16,
        auth_token: String,
    },
    PushPng {
        request_id: u64,
        width: u32,
        height: u32,
        png_bytes: Vec<u8>,
    },
    PushVectors {
        request_id: u64,
        bounds: Rect,
        strip_background: bool,
        strokes: Vec<Stroke>,
    },
    ReversePushPng {
        request_id: u64,
        png_bytes: Vec<u8>,
    },
    Ack {
        request_id: u64,
        ok: bool,
        error: Option<String>,
    },
    Ping,
    Pong,
}

#[derive(Debug)]
pub enum ProtocolError {
    Io(std::io::Error),
    Codec(postcard::Error),
    FrameTooLarge(usize),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Codec(e) => write!(f, "serialization error: {e}"),
            Self::FrameTooLarge(n) => write!(f, "frame {n} exceeds max {MAX_FRAME_BYTES}"),
        }
    }
}

impl std::error::Error for ProtocolError {}
impl From<std::io::Error> for ProtocolError {
    fn from(e: std::io::Error) -> Self { Self::Io(e) }
}
impl From<postcard::Error> for ProtocolError {
    fn from(e: postcard::Error) -> Self { Self::Codec(e) }
}

pub fn write_frame<W: Write>(writer: &mut W, msg: &Message) -> Result<(), ProtocolError> {
    let payload = postcard::to_allocvec(msg)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge(payload.len()));
    }
    let len = payload.len() as u32;
    writer.write_all(&len.to_be_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(())
}

pub fn read_frame<R: Read>(reader: &mut R) -> Result<Message, ProtocolError> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge(len));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok(postcard::from_bytes(&payload)?)
}

pub fn encode_discovery(reply: &DiscoveryReply) -> Result<Vec<u8>, ProtocolError> {
    Ok(postcard::to_allocvec(reply)?)
}

pub fn decode_discovery(bytes: &[u8]) -> Result<DiscoveryReply, ProtocolError> {
    Ok(postcard::from_bytes(bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn round_trip_push_vectors() {
        let msg = Message::PushVectors {
            request_id: 42,
            bounds: Rect { x: 0.0, y: 0.0, width: 400.0, height: 200.0 },
            strip_background: true,
            strokes: vec![Stroke {
                id: 1,
                tool: ToolKind::Pen,
                color: [15, 15, 20, 255],
                base_width: 2.5,
                points: vec![StrokePoint { x: 10.0, y: 20.0, pressure: 0.5, dt_ms: 0 }],
            }],
        };
        let mut buf = Vec::new();
        write_frame(&mut buf, &msg).unwrap();
        assert_eq!(msg, read_frame(&mut Cursor::new(buf)).unwrap());
    }
}
