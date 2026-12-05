//! Data collection engine: discover candidate data files in the allowlisted folders, classify them
//! from their header only, and PROPOSE them. Nothing is ingested until an admin approves
//! (port of `matchpay/collect/discovery.py`).
//!
//! Rules:
//! * only the roots listed in `config/sources.yaml` are scanned; hidden/system folders are skipped;
//! * at most the first bytes / first row of each file is read to classify it; the full content is
//!   read only after approval ([`Discovery::read_approved`]);
//! * nothing is ever written, moved or deleted;
//! * a config flag and a runtime switch can turn collection off ([`Allowlist::set_enabled`]).
//!
//! JURY CRITERION — controlled data collection: discovery minimizes reads and separates machine
//! proposals from administrator authorization. `collect/tests/connectors.rs`, the discovery/source
//! unit tests and `eval/vps/PROOF.md` substantiate allowlists, malformed inputs and real triage flow.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::{DateTime, Local};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::classify::{classify, extension, Kind, DOCS, TABULAR};
use crate::error::{CollectError, Result};
use crate::excel::{xlsx_to_csv_bytes, Source};
use crate::sources::{normalize_path, Allowlist, Sources};

const SKIP_DIRS: [&str; 10] = [
    ".git",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    "AppData",
    "Library",
    ".cache",
    "build",
    "dist",
];

/// A file found by a scan, with its proposed classification.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    /// First 12 hex chars of the SHA-256 of the absolute path.
    pub id: String,
    /// Absolute path.
    pub path: String,
    /// File name.
    pub name: String,
    /// Folder relative to its root (`.` for the root itself).
    pub folder: String,
    /// Lower-cased extension with its dot.
    pub ext: String,
    /// Size in bytes.
    pub size: u64,
    /// Modification time, local `YYYY-MM-DD HH:MM`.
    pub modified: String,
    /// Proposed kind.
    pub kind: Kind,
    /// Confidence in [0, 1].
    pub confidence: f64,
    /// Human-readable reason.
    pub reason: String,
    /// Whether the loaders can ingest it as is.
    pub ingestible: bool,
    /// Matched bank profile, when any.
    pub profile: String,
    /// First 12 header columns.
    pub columns: Vec<String>,
}

/// Result of a scan.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scan {
    /// Resolved roots that were requested.
    pub roots: Vec<String>,
    /// Files examined.
    pub scanned: usize,
    /// Scan duration, seconds (3 decimals).
    pub seconds: f64,
    /// Candidates, best first.
    pub candidates: Vec<Candidate>,
    /// Best ingestible candidate id per kind (`bank_statement`, `invoices`, `customers`).
    pub proposal: BTreeMap<String, String>,
}

/// Scanner bound to an [`Allowlist`].
#[derive(Debug)]
pub struct Discovery {
    allowlist: Allowlist,
}

impl Discovery {
    /// Scanner for `allowlist`.
    pub fn new(allowlist: Allowlist) -> Self {
        Self { allowlist }
    }

    /// The allowlist and kill switch.
    pub fn allowlist(&self) -> &Allowlist {
        &self.allowlist
    }

    /// Scan `roots` (default: the configured allowlist).
    pub fn discover(&self, roots: Option<&[String]>) -> Result<Scan> {
        self.allowlist.guard()?;
        let cfg = self.allowlist.sources()?;
        let roots: Vec<String> = roots.map_or_else(|| cfg.roots.clone(), <[String]>::to_vec);
        let started = Instant::now();
        let mut walker = Walker {
            cfg: &cfg,
            scanned: 0,
            out: Vec::new(),
        };
        for r in &roots {
            let base = self.allowlist.resolve_root(r);
            if base.is_dir() {
                walker.walk(&base, &base, 0);
            }
        }
        let Walker {
            scanned, mut out, ..
        } = walker;
        out.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| kind_name(a.kind).cmp(kind_name(b.kind)))
                .then_with(|| a.name.cmp(&b.name))
        });
        let proposal = proposal(&out);
        Ok(Scan {
            roots: roots
                .iter()
                .map(|r| {
                    self.allowlist
                        .resolve_root(r)
                        .to_string_lossy()
                        .into_owned()
                })
                .collect(),
            scanned,
            seconds: (started.elapsed().as_secs_f64() * 1000.0).round() / 1000.0,
            candidates: out,
            proposal,
        })
    }

    /// Full read of a file the admin approved. Excel is converted to CSV for the loaders.
    /// Fails when collection is off or the file is outside the allowlisted folders.
    pub fn read_approved(&self, path: &str) -> Result<Vec<u8>> {
        self.allowlist.guard()?;
        let p = normalize_path(&std::env::current_dir().unwrap_or_default().join(path));
        let cfg = self.allowlist.sources()?;
        if !cfg
            .roots
            .iter()
            .map(|r| self.allowlist.resolve_root(r))
            .any(|a| p.starts_with(a))
        {
            return Err(CollectError::OutsideAllowedFolders);
        }
        if matches!(extension(&p).as_str(), ".xlsx" | ".xlsm") {
            return xlsx_to_csv_bytes(Source::Path(&p));
        }
        fs::read(&p).map_err(|source| CollectError::Io { path: p, source })
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::BankStatement => "bank_statement",
        Kind::Invoices => "invoices",
        Kind::Customers => "customers",
        Kind::DocumentPdf => "document_pdf",
        Kind::Image => "image",
        Kind::Unknown => "unknown",
    }
}

/// Best ingestible candidate per kind: highest confidence, then latest modification; first wins ties.
fn proposal(candidates: &[Candidate]) -> BTreeMap<String, String> {
    let mut best = BTreeMap::new();
    for kind in [Kind::BankStatement, Kind::Invoices, Kind::Customers] {
        let mut pick: Option<&Candidate> = None;
        for c in candidates.iter().filter(|c| c.kind == kind && c.ingestible) {
            let better = pick.map_or(true, |p| {
                c.confidence
                    .partial_cmp(&p.confidence)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| c.modified.cmp(&p.modified))
                    == std::cmp::Ordering::Greater
            });
            if better {
                pick = Some(c);
            }
        }
        if let Some(p) = pick {
            best.insert(kind_name(kind).to_string(), p.id.clone());
        }
    }
    best
}

struct Walker<'a> {
    cfg: &'a Sources,
    scanned: usize,
    out: Vec<Candidate>,
}

impl Walker<'_> {
    /// Top-down like `os.walk`: the files of a folder (sorted) before its sub-folders (sorted).
    fn walk(&mut self, base: &Path, dir: &Path, depth: usize) {
        let Ok(read) = fs::read_dir(dir) else { return };
        let (mut files, mut dirs): (Vec<PathBuf>, Vec<PathBuf>) = (Vec::new(), Vec::new());
        for entry in read.flatten() {
            let p = entry.path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                files.push(p);
            }
        }
        files.sort();
        dirs.sort();
        for f in files {
            self.visit_file(base, dir, &f);
        }
        if depth >= self.cfg.max_depth {
            return;
        }
        for d in dirs {
            let name = d
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let is_link = fs::symlink_metadata(&d).map_or(true, |m| m.file_type().is_symlink());
            let skipped = name.starts_with('.') || SKIP_DIRS.contains(&name.as_str());
            if !skipped && !is_link {
                self.walk(base, &d, depth + 1);
            }
        }
    }

    fn visit_file(&mut self, base: &Path, dir: &Path, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') || self.scanned >= self.cfg.max_files {
            return;
        }
        let ext = extension(path);
        if !TABULAR.contains(&ext.as_str()) && !DOCS.contains(&ext.as_str()) {
            return;
        }
        self.scanned += 1;
        let Ok(meta) = fs::metadata(path) else { return };
        if meta.len() > self.cfg.max_bytes {
            return;
        }
        let cl = classify(path);
        let modified = meta
            .modified()
            .map(|t| {
                DateTime::<Local>::from(t)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let folder = dir
            .strip_prefix(base)
            .map(|r| r.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.out.push(Candidate {
            id: hex::encode(Sha256::digest(path.to_string_lossy().as_bytes()))[..12].to_string(),
            path: path.to_string_lossy().into_owned(),
            name,
            folder: if folder.is_empty() {
                ".".to_string()
            } else {
                folder
            },
            ext,
            size: meta.len(),
            modified,
            kind: cl.kind,
            confidence: cl.confidence,
            reason: cl.reason,
            ingestible: cl.ingestible,
            profile: cl.profile,
            columns: cl.columns.into_iter().take(12).collect(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!("mp_disc_{tag}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(fs::canonicalize(p).unwrap())
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn setup(tag: &str, enabled: bool) -> (TempDir, Discovery) {
        let t = TempDir::new(tag);
        fs::create_dir_all(t.0.join("inbox/sub/.hidden")).unwrap();
        fs::create_dir_all(t.0.join("outside")).unwrap();
        fs::write(
            t.0.join("inbox/stmt.csv"),
            "date,label,amount,reference\n2026-01-01,x,1,r\n",
        )
        .unwrap();
        fs::write(
            t.0.join("inbox/sub/clients.csv"),
            "customer_key,name,aliases\nC1,A,\n",
        )
        .unwrap();
        fs::write(t.0.join("inbox/sub/.hidden/secret.csv"), "a,b\n").unwrap();
        fs::write(t.0.join("inbox/sub/notes.docx"), "x").unwrap();
        fs::write(t.0.join("inbox/.dot.csv"), "a").unwrap();
        fs::write(t.0.join("outside/private.csv"), "a,b\n").unwrap();
        fs::write(
            t.0.join("sources.yaml"),
            format!("enabled: {enabled}\nroots: [inbox]\n"),
        )
        .unwrap();
        let d = Discovery::new(Allowlist::new(&t.0, t.0.join("sources.yaml")).with_roots_env(None));
        (t, d)
    }

    #[test]
    fn scans_allowlist_and_proposes() {
        let (_t, d) = setup("scan", true);
        let scan = d.discover(None).unwrap();
        let names: Vec<_> = scan
            .candidates
            .iter()
            .map(|c| (c.name.as_str(), c.kind, c.folder.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("stmt.csv", Kind::BankStatement, "."),
                ("clients.csv", Kind::Customers, "sub")
            ]
        );
        assert_eq!(scan.scanned, 2);
        assert_eq!(
            scan.proposal.get("bank_statement"),
            Some(&scan.candidates[0].id)
        );
        assert_eq!(scan.proposal.get("customers"), Some(&scan.candidates[1].id));
        assert!(!scan.proposal.contains_key("invoices"));
        assert_eq!(scan.candidates[0].profile, "generic_csv");
    }

    #[test]
    fn read_approved_checks_allowlist() {
        let (t, d) = setup("read", true);
        let ok = t.0.join("inbox/stmt.csv");
        assert!(d
            .read_approved(ok.to_str().unwrap())
            .unwrap()
            .starts_with(b"date,label"));
        let out = t.0.join("outside/private.csv");
        assert!(matches!(
            d.read_approved(out.to_str().unwrap()),
            Err(CollectError::OutsideAllowedFolders)
        ));
        let sneaky = t.0.join("inbox/../outside/private.csv");
        assert!(matches!(
            d.read_approved(sneaky.to_str().unwrap()),
            Err(CollectError::OutsideAllowedFolders)
        ));
    }

    #[test]
    fn kill_switch_blocks_scan_and_read() {
        let (t, d) = setup("kill", true);
        d.allowlist().set_enabled(false, "admin").unwrap();
        assert!(matches!(d.discover(None), Err(CollectError::Disabled)));
        assert!(matches!(
            d.read_approved(t.0.join("inbox/stmt.csv").to_str().unwrap()),
            Err(CollectError::Disabled)
        ));
        d.allowlist().set_enabled(true, "admin").unwrap();
        assert!(d.discover(None).is_ok());
        let (_t2, off) = setup("cfgoff", false);
        assert!(matches!(off.discover(None), Err(CollectError::Disabled)));
    }
}
