use std::error::Error;

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{DateTime, Utc};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};

use crate::modes::Mode;

const ENVELOPE_PREFIX: &[u8; 8] = b"TBMEM001";
const NONCE_LENGTH: usize = 12;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MemorySnapshot {
    pub(crate) mode: Mode,
    pub(crate) saved_at: DateTime<Utc>,
    pub(crate) version: u64,
    pub(crate) summary: String,
}

impl MemorySnapshot {
    pub(crate) fn new(mode: Mode, version: u64, summary: String) -> Self {
        Self {
            mode,
            saved_at: Utc::now(),
            version,
            summary,
        }
    }

    pub(crate) fn to_text(&self) -> String {
        format!(
            "[\nmode: {}\nTime: {}\nVersion: {}\n]\n{}",
            self.mode.label(),
            self.saved_at.to_rfc3339(),
            self.version,
            self.summary.trim()
        )
    }

    pub(crate) fn from_text(text: &str) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let (header, summary) = text
            .split_once("\n]\n")
            .ok_or("memory snapshot header is missing")?;
        let header = header
            .strip_prefix("[\n")
            .ok_or("invalid snapshot header")?;
        let mut lines = header.lines();
        let mode = lines
            .next()
            .and_then(|line| line.strip_prefix("mode: "))
            .ok_or("snapshot mode is missing")?
            .parse::<Mode>()
            .map_err(|_| "snapshot contains an unknown mode")?;
        let saved_at_text = lines
            .next()
            .and_then(|line| line.strip_prefix("Time: "))
            .ok_or("snapshot time is missing")?;
        let saved_at = DateTime::parse_from_rfc3339(saved_at_text)?.with_timezone(&Utc);
        let version = lines
            .next()
            .and_then(|line| line.strip_prefix("Version: "))
            .ok_or("snapshot version is missing")?
            .parse::<u64>()?;
        if lines.next().is_some() {
            return Err("snapshot header contains unexpected fields".into());
        }
        Ok(Self {
            mode,
            saved_at,
            version,
            summary: summary.trim().to_owned(),
        })
    }
}

pub(crate) fn encryption_key_from_env(
    value: &str,
) -> Result<[u8; 32], Box<dyn Error + Send + Sync>> {
    let decoded = STANDARD.decode(value.trim())?;
    decoded
        .try_into()
        .map_err(|_| "MEMORY_ENCRYPTION_KEY must be base64 encoding of exactly 32 bytes".into())
}

pub(crate) fn encrypt(
    plaintext: &[u8],
    key: &[u8; 32],
) -> Result<Vec<u8>, Box<dyn Error + Send + Sync>> {
    let cipher = Aes256Gcm::new_from_slice(key)?;
    let mut nonce = [0_u8; NONCE_LENGTH];
    OsRng.fill_bytes(&mut nonce);
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext)
        .map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::Other, "AES-256-GCM encryption failed")
        })?;
    let mut envelope = Vec::with_capacity(ENVELOPE_PREFIX.len() + NONCE_LENGTH + ciphertext.len());
    envelope.extend_from_slice(ENVELOPE_PREFIX);
    envelope.extend_from_slice(&nonce);
    envelope.extend_from_slice(&ciphertext);
    Ok(envelope)
}

pub(crate) fn decrypt(
    envelope: &[u8],
    key: &[u8; 32],
) -> Result<Vec<u8>, Box<dyn Error + Send + Sync>> {
    let header_len = ENVELOPE_PREFIX.len() + NONCE_LENGTH;
    if envelope.len() <= header_len || !envelope.starts_with(ENVELOPE_PREFIX) {
        return Err("invalid encrypted memory envelope".into());
    }
    let cipher = Aes256Gcm::new_from_slice(key)?;
    let nonce = Nonce::from_slice(&envelope[ENVELOPE_PREFIX.len()..header_len]);
    cipher.decrypt(nonce, &envelope[header_len..]).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "AES-256-GCM authentication or decryption failed",
        )
        .into()
    })
}

pub(crate) fn object_key(mode: Mode) -> String {
    format!("modes/{}/memory.txt.enc", mode.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_header_round_trips_mode_time_version_and_summary() {
        let snapshot = MemorySnapshot::new(Mode::Academic, 4, "A concise summary.".to_owned());
        let text = snapshot.to_text();
        assert!(text.starts_with("[\nmode: Academic\nTime: "));
        assert_eq!(MemorySnapshot::from_text(&text).unwrap(), snapshot);
    }

    #[test]
    fn aes_gcm_round_trip_authenticates_the_encrypted_content() {
        let key = [7_u8; 32];
        let encrypted = encrypt(b"private memory", &key).unwrap();
        assert_ne!(encrypted, b"private memory");
        assert_eq!(decrypt(&encrypted, &key).unwrap(), b"private memory");

        let mut modified = encrypted;
        *modified.last_mut().unwrap() ^= 1;
        assert!(decrypt(&modified, &key).is_err());
    }

    #[test]
    fn encryption_key_must_decode_to_32_bytes() {
        assert!(encryption_key_from_env(&STANDARD.encode([1_u8; 32])).is_ok());
        assert!(encryption_key_from_env(&STANDARD.encode([1_u8; 31])).is_err());
    }

    #[test]
    fn object_keys_are_mode_scoped() {
        assert_eq!(object_key(Mode::Rules), "modes/rules/memory.txt.enc");
    }
}
