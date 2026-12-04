//! The zero-ingestion entry probe: walks ONLY the allowlisted folders (bounded by `max_depth`,
//! `max_files`, `max_bytes`, skipping hidden folders and symlinks), fingerprints each candidate
//! from its header, and checks whether the allowlisted service ports answer a TCP connect.
//! Nothing is sent to a port and nothing is ingested. The kill switch stops everything.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use matchpay_collect::classify::{extension, DOCS, TABULAR};
use matchpay_collect::Allowlist;
use matchpay_core::platform::GateConfig;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::Result;
use crate::fingerprint::{self, ArtifactKind, Fingerprint};

const SKIP_DIRS: [&str; 5] = ["node_modules", "__pycache__", ".git", "target", "venv"];
const SQLITE_EXT: [&str; 3] = [".db", ".sqlite", ".sqlite3"];

/// A file (or SQLite table) found by the probe.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileFinding {
    /// Stable id: hash of connector kind and location.
    pub source_id: String,
    /// Location (path, or `path#table`).
    pub location: String,
    /// File name.
    pub name: String,
    /// Folder relative to its root.
    pub folder: String,
    /// Size in bytes.
    pub size: u64,
    /// Modification time.
    pub modified: String,
    /// Artifact kind.
    pub artifact: ArtifactKind,
    /// Header fingerprint (`None` when unreadable or a document).
    pub fingerprint: Option<Fingerprint>,
    /// Read error, if any.
    pub error: String,
}

/// A service port answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PortFinding {
    /// Host.
    pub host: String,
    /// Service name (`odoo`, `postgres`, …).
    pub service: String,
    /// Port.
    pub port: u16,
    /// Accepted a TCP connection.
    pub open: bool,
    /// Connect time.
    pub ms: u64,
}

/// Stable source id.
pub fn source_id(kind: &str, location: &str) -> String {
    format!(
        "src-{}",
        &hex::encode(Sha256::digest(format!("{kind}|{location}")))[..16]
    )
}

fn modified(p: &Path) -> String {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .map(|t| {
            chrono::DateTime::<chrono::Local>::from(t)
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

/// Walk the allowlisted roots and fingerprint every candidate. Returns findings and files seen.
pub fn probe_files(
    allowlist: &Allowlist,
    cfg: &GateConfig,
) -> Result<(Vec<FileFinding>, usize, Vec<String>)> {
    allowlist.guard()?;
    let sources = allowlist.sources()?;
    let mut w = Walker {
        cfg,
        max_depth: sources.max_depth,
        max_files: sources.max_files,
        max_bytes: sources.max_bytes,
        seen: 0,
        out: Vec::new(),
    };
    let mut roots = Vec::new();
    for r in &sources.roots {
        let base = allowlist.resolve_root(r);
        roots.push(base.display().to_string());
        if base.is_dir() {
            w.walk(&base, &base, 0);
        }
    }
    Ok((w.out, w.seen, roots))
}

struct Walker<'a> {
    cfg: &'a GateConfig,
    max_depth: usize,
    max_files: usize,
    max_bytes: u64,
    seen: usize,
    out: Vec<FileFinding>,
}

impl Walker<'_> {
    fn walk(&mut self, base: &Path, dir: &Path, depth: usize) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let (mut files, mut dirs): (Vec<PathBuf>, Vec<PathBuf>) = (Vec::new(), Vec::new());
        for e in read.flatten() {
            let p = e.path();
            let link = std::fs::symlink_metadata(&p).map_or(true, |m| m.file_type().is_symlink());
            if link {
                continue;
            }
            if p.is_dir() {
                dirs.push(p);
            } else {
                files.push(p);
            }
        }
        files.sort();
        dirs.sort();
        for f in files {
            self.visit(base, &f);
        }
        if depth >= self.max_depth {
            return;
        }
        for d in dirs {
            let name = d
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
                self.walk(base, &d, depth + 1);
            }
        }
    }

    fn visit(&mut self, base: &Path, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') || self.seen >= self.max_files {
            return;
        }
        let ext = extension(path);
        let is_log = self
            .cfg
            .log_globs
            .iter()
            .any(|g| g.eq_ignore_ascii_case(&ext));
        let is_sqlite = SQLITE_EXT.contains(&ext.as_str());
        if !(TABULAR.contains(&ext.as_str()) || DOCS.contains(&ext.as_str()) || is_log || is_sqlite)
        {
            return;
        }
        self.seen += 1;
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let folder = path
            .parent()
            .and_then(|p| p.strip_prefix(base).ok())
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let location = path.display().to_string();
        let mk = |artifact: ArtifactKind,
                  location: String,
                  fp: Option<Fingerprint>,
                  error: String| FileFinding {
            source_id: source_id(artifact.connector(), &location),
            location,
            name: name.clone(),
            folder: folder.clone(),
            size,
            modified: modified(path),
            artifact,
            fingerprint: fp,
            error,
        };
        if size > self.max_bytes {
            self.out.push(mk(
                ArtifactKind::Document,
                location,
                None,
                format!("larger than {} bytes", self.max_bytes),
            ));
            return;
        }
        let (hb, hr) = (self.cfg.header_bytes, self.cfg.header_rows);
        if is_sqlite && fingerprint::is_sqlite(path) {
            match fingerprint::sqlite_tables(path, hr) {
                Ok(tables) => {
                    for (t, fp) in tables {
                        self.out.push(mk(
                            ArtifactKind::Sqlite,
                            format!("{location}#{t}"),
                            Some(fp),
                            String::new(),
                        ));
                    }
                }
                Err(e) => self
                    .out
                    .push(mk(ArtifactKind::Sqlite, location, None, e.to_string())),
            }
            return;
        }
        let result = if is_log {
            Some(fingerprint::log(path, hb, hr).map(|f| (ArtifactKind::Log, f)))
        } else if TABULAR.contains(&ext.as_str()) {
            Some(fingerprint::tabular(path, hb, hr).map(|f| (ArtifactKind::Tabular, f)))
        } else {
            None
        };
        match result {
            Some(Ok((kind, fp))) => self.out.push(mk(kind, location, Some(fp), String::new())),
            Some(Err(e)) => self
                .out
                .push(mk(ArtifactKind::Tabular, location, None, e.to_string())),
            None => self
                .out
                .push(mk(ArtifactKind::Document, location, None, String::new())),
        }
    }
}

/// Connect-only check of the allowlisted host:ports. Nothing is sent.
pub async fn probe_ports(cfg: &GateConfig) -> Vec<PortFinding> {
    let timeout = Duration::from_millis(cfg.connect_timeout_ms.max(1));
    let mut out = Vec::new();
    for host in &cfg.hosts {
        for (service, port) in &cfg.ports {
            let started = Instant::now();
            let open = matches!(
                tokio::time::timeout(
                    timeout,
                    tokio::net::TcpStream::connect((host.as_str(), *port))
                )
                .await,
                Ok(Ok(_))
            );
            out.push(PortFinding {
                host: host.clone(),
                service: service.clone(),
                port: *port,
                open,
                ms: started.elapsed().as_millis() as u64,
            });
        }
    }
    out
}
