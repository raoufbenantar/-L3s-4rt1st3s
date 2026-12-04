//! Header-only classification of a candidate file (port of `discovery.classify`).
//! At most the first 4096 bytes (CSV) or the first row (Excel) are read.

use std::collections::BTreeSet;
use std::path::Path;

use matchpay_core::normalize::strip_accents;

use crate::csv_loader::{CUSTOMER_COLUMNS, INVOICE_COLUMNS};
use crate::decode::{decode, first_line};
use crate::error::{CollectError, Result};
use crate::excel::{xlsx_rows, Source};
use crate::profile::detect_profile;

/// Tabular extensions the engine can read.
pub const TABULAR: [&str; 4] = [".csv", ".txt", ".xlsx", ".xlsm"];
/// Document extensions that are listed but not ingestible yet.
pub const DOCS: [&str; 4] = [".pdf", ".png", ".jpg", ".jpeg"];

/// File kind proposed to the admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Bank statement.
    BankStatement,
    /// Invoice list.
    Invoices,
    /// Customer list.
    Customers,
    /// PDF document (OCR/table extraction not built).
    DocumentPdf,
    /// Image (OCR not built).
    Image,
    /// Nothing recognised.
    Unknown,
}

/// Outcome of [`classify`].
#[derive(Debug, Clone, PartialEq)]
pub struct Classification {
    /// Proposed kind.
    pub kind: Kind,
    /// Confidence in [0, 1].
    pub confidence: f64,
    /// Human-readable (French) reason.
    pub reason: String,
    /// Whether the loaders can ingest it as is.
    pub ingestible: bool,
    /// Matched bank profile (statements only).
    pub profile: String,
    /// Header columns.
    pub columns: Vec<String>,
}

impl Classification {
    fn new(
        kind: Kind,
        confidence: f64,
        reason: impl Into<String>,
        ingestible: bool,
        profile: &str,
        columns: Vec<String>,
    ) -> Self {
        Self {
            kind,
            confidence,
            reason: reason.into(),
            ingestible,
            profile: profile.to_string(),
            columns,
        }
    }
}

/// Lower-cased extension with its dot (`.CSV` -> `.csv`), empty when there is none.
pub fn extension(path: &Path) -> String {
    path.extension().map_or_else(String::new, |e| {
        format!(".{}", e.to_string_lossy().to_lowercase())
    })
}

fn is_excel(path: &Path) -> bool {
    matches!(extension(path).as_str(), ".xlsx" | ".xlsm")
}

/// Header columns of `path` plus the raw head bytes (empty for Excel).
fn header(path: &Path) -> Result<(Vec<String>, Vec<u8>)> {
    if is_excel(path) {
        let rows = xlsx_rows(Source::Path(path), Some(1))?;
        return Ok((rows.into_iter().next().unwrap_or_default(), Vec::new()));
    }
    use std::io::Read;
    let io = |source| CollectError::Io {
        path: path.to_path_buf(),
        source,
    };
    let mut head = Vec::new();
    std::fs::File::open(path)
        .map_err(io)?
        .take(4096)
        .read_to_end(&mut head)
        .map_err(io)?;
    // utf-8-sig, then cp1256, then latin-1 (the fallback chain of `decode`).
    let text = decode(&head, "utf-8-sig").unwrap_or_default();
    let first = first_line(&text);
    let delim = if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    };
    Ok((
        first.split(delim).map(|c| c.trim().to_string()).collect(),
        head,
    ))
}

/// Accent-stripped, lower-cased, trimmed column names.
fn normalised(columns: &[String]) -> BTreeSet<String> {
    columns
        .iter()
        .map(|c| strip_accents(c).to_lowercase().trim().to_string())
        .collect()
}

fn io_error_name(e: &CollectError) -> &'static str {
    match e {
        CollectError::Io { source, .. }
            if source.kind() == std::io::ErrorKind::PermissionDenied =>
        {
            "PermissionError"
        }
        CollectError::Io { .. } => "OSError",
        _ => "BadZipFile",
    }
}

/// Classify `path` from its extension and header.
pub fn classify(path: &Path) -> Classification {
    let ext = extension(path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if DOCS.contains(&ext.as_str()) {
        if ext == ".pdf" {
            let has = |keys: &[&str]| keys.iter().any(|k| name.contains(k));
            let hint = if has(&["releve", "relevé", "statement", "extrait"]) {
                "relevé"
            } else if has(&["facture", "invoice"]) {
                "facture"
            } else {
                "document"
            };
            return Classification::new(
                Kind::DocumentPdf,
                0.5,
                format!("PDF ({hint}) : extraction de tableau/OCR = prochaine version"),
                false,
                "",
                vec![],
            );
        }
        return Classification::new(
            Kind::Image,
            0.3,
            "image : OCR local = prochaine version",
            false,
            "",
            vec![],
        );
    }
    if !TABULAR.contains(&ext.as_str()) {
        return Classification::new(
            Kind::Unknown,
            0.0,
            "format non pris en charge",
            false,
            "",
            vec![],
        );
    }
    let (cols, head) = match header(path) {
        Ok(h) => h,
        Err(e) => {
            return Classification::new(
                Kind::Unknown,
                0.0,
                format!("illisible ({})", io_error_name(&e)),
                false,
                "",
                vec![],
            )
        }
    };
    classify_header(cols, &head)
}

/// Classification of an already-read header (`head` is the raw CSV head, empty for Excel).
fn classify_header(cols: Vec<String>, head: &[u8]) -> Classification {
    if !head.is_empty() {
        if let Ok(prof) = detect_profile(head) {
            return Classification::new(
                Kind::BankStatement,
                0.95,
                format!("en-tête reconnu : profil bancaire « {prof} »"),
                true,
                &prof,
                cols,
            );
        }
    }
    let n = normalised(&cols);
    let all_in = |need: &[&str]| need.iter().all(|c| n.contains(&c.to_lowercase()));
    let any_in = |keys: &[&str]| keys.iter().any(|k| n.contains(*k));
    if all_in(&INVOICE_COLUMNS) {
        return Classification::new(
            Kind::Invoices,
            0.95,
            "colonnes factures complètes (n°, client, dates, montant, reste)",
            true,
            "",
            cols,
        );
    }
    if all_in(&CUSTOMER_COLUMNS) && !(n.contains("invoice_no") || n.contains("amount")) {
        return Classification::new(
            Kind::Customers,
            0.9,
            "colonnes clients (clé, nom, alias)",
            true,
            "",
            cols,
        );
    }
    if any_in(&["libelle", "label", "debit", "credit"]) && any_in(&["date", "date operation"]) {
        return Classification::new(
            Kind::BankStatement,
            0.5,
            "ressemble à un relevé, format bancaire inconnu : profil à créer",
            false,
            "",
            cols,
        );
    }
    if n.iter()
        .any(|c| c.contains("facture") || c.contains("invoice"))
    {
        return Classification::new(
            Kind::Invoices,
            0.4,
            "ressemble à des factures, colonnes à mapper",
            false,
            "",
            cols,
        );
    }
    Classification::new(Kind::Unknown, 0.1, "aucun schéma reconnu", false, "", cols)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cols(s: &str) -> Vec<String> {
        s.split(',').map(str::to_string).collect()
    }

    #[test]
    fn header_rules() {
        let c = classify_header(
            cols("invoice_no,customer_key,date,due_date,amount,residual"),
            b"",
        );
        assert_eq!(
            (c.kind, c.confidence, c.ingestible),
            (Kind::Invoices, 0.95, true)
        );
        let c = classify_header(cols("customer_key,name,aliases"), b"");
        assert_eq!((c.kind, c.confidence), (Kind::Customers, 0.9));
        let c = classify_header(cols("Date,Libellé,Montant"), b"");
        assert_eq!(
            (c.kind, c.confidence, c.ingestible),
            (Kind::BankStatement, 0.5, false)
        );
        let c = classify_header(cols("N° Facture,Client"), b"");
        assert_eq!((c.kind, c.confidence), (Kind::Invoices, 0.4));
        assert_eq!(classify_header(cols("a,b"), b"").kind, Kind::Unknown);
        let c = classify_header(
            cols("date,label,amount,reference"),
            b"date,label,amount,reference\n",
        );
        assert_eq!(
            (c.kind, c.profile.as_str()),
            (Kind::BankStatement, "generic_csv")
        );
    }

    #[test]
    fn documents_and_extensions() {
        let c = classify(Path::new("/x/Releve_Octobre.PDF"));
        assert_eq!(
            c.reason,
            "PDF (relevé) : extraction de tableau/OCR = prochaine version"
        );
        assert_eq!(classify(Path::new("scan.jpg")).kind, Kind::Image);
        assert_eq!(classify(Path::new("a.exe")).kind, Kind::Unknown);
        assert_eq!(extension(Path::new("A.XLSX")), ".xlsx");
    }
}
