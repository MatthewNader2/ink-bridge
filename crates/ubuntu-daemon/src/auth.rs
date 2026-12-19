use anyhow::{Context, Result};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct AuthStore {
    tokens_path: PathBuf,
    tokens: Mutex<HashSet<String>>,
    active_pin: Mutex<Option<String>>,
}

impl AuthStore {
    pub fn load(enable_pairing: bool) -> Result<Self> {
        let base = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let dir = PathBuf::from(base).join(".config/ink-bridge");
        fs::create_dir_all(&dir)?;
        let tokens_path = dir.join("tokens.txt");

        let mut tokens = HashSet::new();
        if let Ok(content) = fs::read_to_string(&tokens_path) {
            for line in content.lines().map(str::trim).filter(|l| !l.is_empty()) {
                tokens.insert(line.to_string());
            }
        }

        let active_pin = if enable_pairing || tokens.is_empty() {
            Some(random_pin()?)
        } else {
            None
        };

        Ok(Self {
            tokens_path,
            tokens: Mutex::new(tokens),
            active_pin: Mutex::new(active_pin),
        })
    }

    pub fn active_pin(&self) -> Option<String> {
        self.active_pin.lock().unwrap().clone()
    }

    pub fn verify_token(&self, token: &str) -> bool {
        self.tokens.lock().unwrap().contains(token)
    }

    pub fn try_pair(&self, pin: &str) -> Result<Option<String>> {
        let mut pin_guard = self.active_pin.lock().unwrap();
        let matches = pin_guard.as_deref() == Some(pin.trim());
        if !matches {
            return Ok(None);
        }

        let token = random_hex_token()?;
        let mut tokens = self.tokens.lock().unwrap();
        tokens.insert(token.clone());
        let serialized: String = tokens.iter().map(|t| format!("{t}\n")).collect();
        fs::write(&self.tokens_path, serialized)?;
        *pin_guard = None; // One-time PIN consumed
        Ok(Some(token))
    }
}

fn random_bytes(buf: &mut [u8]) -> Result<()> {
    File::open("/dev/urandom")
        .context("failed to open /dev/urandom")?
        .read_exact(buf)?;
    Ok(())
}

fn random_pin() -> Result<String> {
    let mut b = [0u8; 4];
    random_bytes(&mut b)?;
    let n = u32::from_ne_bytes(b) % 1_000_000;
    Ok(format!("{n:06}"))
}

fn random_hex_token() -> Result<String> {
    let mut b = [0u8; 32];
    random_bytes(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}
