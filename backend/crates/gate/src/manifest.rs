//! The signed `DiscoveryManifest` the gate publishes to `/sources`: what exists, how it was
//! classified, and which service ports answered. HMAC-SHA256 over the canonical JSON with a
//! local key (`data/generated/manifest.key`) lets the server detect a tampered manifest before an
//! approval is applied.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{GateError, Result};

/// One source in the manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// Registry id.
    pub source_id: String,
    /// Connector kind.
    pub connector_kind: String,
    /// Location.
    pub location: String,
    /// File name.
    pub name: String,
    /// Size.
    pub size: u64,
    /// Class.
    pub source_class: String,
    /// Confidence.
    pub confidence: f64,
    /// Route.
    pub route: String,
    /// Who decided.
    pub decided_by: String,
    /// Restricted PII present.
    pub contains_pii: bool,
    /// Target table.
    pub target_table: String,
    /// Loader can ingest it today.
    pub ingestible: bool,
    /// Columns seen in the header.
    pub columns: Vec<String>,
}

/// A port answer in the manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestPort {
    /// Host.
    pub host: String,
    /// Service.
    pub service: String,
    /// Port.
    pub port: u16,
    /// Open.
    pub open: bool,
}

/// The manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscoveryManifest {
    /// Id.
    pub manifest_id: String,
    /// Scanning host.
    pub host_id: String,
    /// Time.
    pub generated_at: String,
    /// Roots scanned.
    pub roots: Vec<String>,
    /// Files seen.
    pub scanned: usize,
    /// Duration.
    pub seconds: f64,
    /// Sources.
    pub sources: Vec<ManifestEntry>,
    /// Ports.
    pub ports: Vec<ManifestPort>,
    /// Hex HMAC-SHA256 of the manifest with an empty signature.
    pub signature: String,
}

/// HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k = if key.len() > BLOCK {
        Sha256::digest(key).to_vec()
    } else {
        key.to_vec()
    };
    k.resize(BLOCK, 0);
    let ipad: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    let inner = Sha256::new()
        .chain_update(ipad)
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(opad)
        .chain_update(inner)
        .finalize()
        .into()
}

impl DiscoveryManifest {
    fn digest(&self, key: &[u8]) -> Result<String> {
        let mut unsigned = self.clone();
        unsigned.signature.clear();
        Ok(hex::encode(hmac_sha256(
            key,
            &serde_json::to_vec(&unsigned)?,
        )))
    }

    /// Sign in place.
    pub fn sign(&mut self, key: &[u8]) -> Result<()> {
        self.signature = self.digest(key)?;
        Ok(())
    }

    /// Verify the signature.
    pub fn verify(&self, key: &[u8]) -> Result<()> {
        if !self.signature.is_empty() && self.digest(key)? == self.signature {
            Ok(())
        } else {
            Err(GateError::BadSignature)
        }
    }
}

/// Read the 32-byte manifest key, creating it on first use (from the OS RNG when available).
pub fn load_or_create_key(path: &Path) -> Result<Vec<u8>> {
    let io = |source| GateError::Io {
        path: path.display().to_string(),
        source,
    };
    if let Ok(k) = std::fs::read(path) {
        if k.len() >= 32 {
            return Ok(k);
        }
    }
    let mut key = vec![0u8; 32];
    let from_os = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut key))
        .is_ok();
    if !from_os {
        let seed = format!(
            "{:?}{}{:p}",
            std::time::SystemTime::now(),
            std::process::id(),
            &key
        );
        key = Sha256::digest(seed).to_vec();
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    std::fs::write(path, &key).map_err(io)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_rfc4231_case_2() {
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            hex::encode(mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn tampering_breaks_the_signature() {
        let mut m = DiscoveryManifest {
            manifest_id: "m".into(),
            host_id: "h".into(),
            generated_at: "t".into(),
            roots: vec![],
            scanned: 0,
            seconds: 0.0,
            sources: vec![],
            ports: vec![],
            signature: String::new(),
        };
        m.sign(b"k").unwrap();
        assert!(m.verify(b"k").is_ok());
        m.scanned = 99;
        assert!(m.verify(b"k").is_err());
    }
}
