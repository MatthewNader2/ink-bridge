use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Debug, Default, Clone)]
pub struct ClientConfig {
    pub host_addr: Option<SocketAddr>,
    pub auth_token: Option<String>,
}

impl ClientConfig {
    fn path() -> PathBuf {
        let base = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(base).join(".config/ink-bridge/client.cfg")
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
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let host = self.host_addr.map(|a| a.to_string()).unwrap_or_default();
        let token = self.auth_token.as_deref().unwrap_or_default();
        let _ = fs::write(path, format!("host={host}\ntoken={token}\n"));
    }
}
