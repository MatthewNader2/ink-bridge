use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Debug, Default, Clone)]
pub struct ClientConfig {
    pub host_addr: Option<SocketAddr>,
    pub auth_token: Option<String>,
}

fn config_dir() -> PathBuf {
    let base = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join(".config/ink-bridge")
}

impl ClientConfig {
    fn path() -> PathBuf {
        config_dir().join("client.cfg")
    }

    pub fn load() -> Self {
        let Ok(content) = fs::read_to_string(Self::path()) else {
            return Self::default();
        };
        let mut cfg = Self::default();
        for line in content.lines() {
            if let Some(v) = line.strip_prefix("host=") {
                cfg.host_addr = v.trim().parse().ok();
            } else if let Some(v) = line.strip_prefix("token=") {
                let t = v.trim();
                if !t.is_empty() {
                    cfg.auth_token = Some(t.to_string());
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = fs::create_dir_all(&dir);
        let host = self.host_addr.map(|a| a.to_string()).unwrap_or_default();
        let token = self.auth_token.as_deref().unwrap_or_default();
        let _ = fs::write(Self::path(), format!("host={host}\ntoken={token}\n"));
    }
}

/// Atomic crash-safe write: writes `.tmp`, preserves `.bak`, then renames into place.
pub fn save_strokes_autosave(strokes: &[ink_protocol::Stroke]) {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    let main_path = dir.join("autosave.ink");
    let bak_path = dir.join("autosave.bak.ink");
    let tmp_path = dir.join("autosave.ink.tmp");

    let Ok(bytes) = postcard::to_allocvec(&strokes.to_vec()) else {
        return;
    };
    if fs::write(&tmp_path, &bytes).is_ok() {
        if main_path.exists() {
            let _ = fs::copy(&main_path, &bak_path);
        }
        let _ = fs::rename(&tmp_path, &main_path);
    }
}

/// Loads `autosave.ink`, automatically falling back to `autosave.bak.ink` if corrupted.
pub fn load_strokes_autosave() -> Vec<ink_protocol::Stroke> {
    let dir = config_dir();
    for name in ["autosave.ink", "autosave.bak.ink"] {
        if let Ok(bytes) = fs::read(dir.join(name))
            && let Ok(strokes) = postcard::from_bytes::<Vec<ink_protocol::Stroke>>(&bytes)
        {
            return strokes;
        }
    }
    Vec::new()
}
