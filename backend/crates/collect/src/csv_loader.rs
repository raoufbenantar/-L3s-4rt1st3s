//! C1/C2 connectors: bank statement CSV (per-bank profile), invoices and customers
//! (port of `matchpay/collect/csv_loader.py`).
//!
//! Read-only: bytes are parsed, never modified. Every bank line gets a stable `line_id` built from
//! the file hash and its position, so two genuine identical payments on the same day both survive,
//! and re-importing the same file is detected.

use std::collections::HashMap;
use std::path::Path;

use chrono::NaiveDate;
use matchpay_core::domain::{DimCustomer, FactBankLine, FactInvoice, LineType};
use matchpay_core::money::{parse_amount, parse_amount_any};
use matchpay_core::normalize as nz;
use sha2::{Digest, Sha256};

use crate::decode::decode;
use crate::error::{CollectError, Result};
use crate::profile::{detect_profile, load_profile, Profile};

/// Required invoice columns.
pub const INVOICE_COLUMNS: [&str; 6] = [
    "invoice_no",
    "customer_key",
    "date",
    "due_date",
    "amount",
    "residual",
];
/// Required customer columns.
pub const CUSTOMER_COLUMNS: [&str; 2] = ["customer_key", "name"];

/// Result of importing one statement.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportResult {
    /// Parsed lines, in file order.
    pub lines: Vec<FactBankLine>,
    /// First 16 hex chars of the SHA-256 of the raw file.
    pub file_hash: String,
    /// Profile used.
    pub profile: String,
    /// Non-blocking remarks (identical rows).
    pub warnings: Vec<String>,
}

/// A parsed CSV: header plus rows addressed by column name (last duplicate header wins,
/// short rows yield `None`, like `csv.DictReader`).
struct Table {
    index: HashMap<String, usize>,
    rows: Vec<csv::StringRecord>,
}

impl Table {
    fn parse(text: &str, delimiter: u8) -> Result<Self> {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(true)
            .flexible(true)
            .from_reader(text.as_bytes());
        let csv_err = |e: csv::Error| CollectError::invalid(format!("malformed CSV: {e}"));
        let headers: Vec<String> = reader
            .headers()
            .map_err(csv_err)?
            .iter()
            .map(str::to_owned)
            .collect();
        let rows = reader
            .records()
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(csv_err)?;
        let index = headers
            .iter()
            .enumerate()
            .map(|(i, h)| (h.clone(), i))
            .collect();
        Ok(Self { index, rows })
    }

    fn has(&self, column: &str) -> bool {
        self.index.contains_key(column)
    }

    fn cell<'a>(&self, row: &'a csv::StringRecord, column: &str) -> Option<&'a str> {
        self.index.get(column).and_then(|&i| row.get(i))
    }
}

/// `sha256(raw)[:16]` as hex.
fn file_hash(raw: &[u8]) -> String {
    hex::encode(Sha256::digest(raw))[..16].to_string()
}

/// Stable line id: `sha256("<file_hash>:<pos>")[:12]` as hex.
fn line_id(file_hash: &str, pos: usize) -> String {
    hex::encode(Sha256::digest(format!("{file_hash}:{pos}").as_bytes()))[..12].to_string()
}

/// Parse a date with the Python `strptime` directives used by the profiles (`%Y %m %d`, any literals).
fn parse_date(text: &str, format: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), format).ok()
}

fn statement_amount(table: &Table, row: &csv::StringRecord, prof: &Profile) -> Result<i64> {
    let amount = |key: &str| -> Result<i64> {
        let text = prof
            .column(key)
            .and_then(|c| table.cell(row, c))
            .unwrap_or("");
        Ok(parse_amount(text, &prof.decimal, &prof.thousands)?)
    };
    if prof.column("amount").is_some() {
        amount("amount")
    } else {
        Ok(amount("credit")? - amount("debit")?)
    }
}

/// Parse a bank statement. `profile` is detected from the header when `None`.
pub fn load_statement_bytes(
    raw: &[u8],
    profile: Option<&str>,
    source_name: &str,
) -> Result<ImportResult> {
    let profile_name = match profile {
        Some(p) => p.to_string(),
        None => detect_profile(raw)?,
    };
    let prof = load_profile(&profile_name)?;
    let text = decode(raw, &prof.encoding)?;
    let file_hash = file_hash(raw);
    let table = Table::parse(&text, prof.delimiter_byte())?;
    let missing: Vec<String> = prof
        .column_names()
        .into_iter()
        .filter(|c| !table.has(c))
        .map(|c| format!("missing column '{c}' for profile {profile_name}"))
        .collect();
    if !missing.is_empty() {
        return Err(CollectError::Validation(missing));
    }
    // Required by the check above, so these lookups cannot fail for well-formed profiles.
    let (date_col, label_col) = (
        prof.column("date").unwrap_or(""),
        prof.column("label").unwrap_or(""),
    );
    let reference_col = prof.column("reference");

    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for (pos, row) in table.rows.iter().enumerate() {
        let rowno = pos + 2;
        let raw_date = table.cell(row, date_col).unwrap_or("");
        let Some(date) = parse_date(raw_date, &prof.date_format) else {
            problems.push(format!("row {rowno}: bad date '{raw_date}'"));
            continue;
        };
        let amount = match statement_amount(&table, row, &prof) {
            Ok(a) => a,
            Err(e) => {
                problems.push(format!("row {rowno}: {e}"));
                continue;
            }
        };
        let label = table.cell(row, label_col).unwrap_or("").trim().to_string();
        lines.push(FactBankLine {
            line_id: line_id(&file_hash, pos),
            date,
            amount,
            bank: prof.bank.clone(),
            reference: reference_col
                .and_then(|c| table.cell(row, c))
                .unwrap_or("")
                .trim()
                .to_string(),
            cheque_no: nz::extract_cheque_no(&label),
            source_file: source_name.to_string(),
            position: pos as i64,
            label_clean: nz::clean(&label),
            label_raw: label,
            line_type: LineType::Unknown,
            quality_score: 1.0,
        });
    }
    if !problems.is_empty() {
        return Err(CollectError::Validation(problems));
    }
    if lines.is_empty() {
        return Err(CollectError::invalid("statement has no lines"));
    }
    let warnings = duplicate_warnings(&lines);
    Ok(ImportResult {
        lines,
        file_hash,
        profile: profile_name,
        warnings,
    })
}

/// Same date+amount+label twice is legal (two real payments) but worth a look.
fn duplicate_warnings(lines: &[FactBankLine]) -> Vec<String> {
    let mut seen: HashMap<(NaiveDate, i64, &str), i64> = HashMap::new();
    let mut warnings = Vec::new();
    for l in lines {
        if let Some(prev) = seen.insert((l.date, l.amount, l.label_raw.as_str()), l.position) {
            warnings.push(format!(
                "rows {} and {} are identical; both kept (two payments?)",
                prev + 2,
                l.position + 2
            ));
        }
    }
    warnings
}

/// Parse a bank statement file; the file name becomes `source_file`.
pub fn load_statement(path: &Path, profile: Option<&str>) -> Result<ImportResult> {
    let raw = read_file(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    load_statement_bytes(&raw, profile, &name)
}

pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|source| CollectError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Rows of an invoice/customer CSV: UTF-8, delimiter guessed from the first 2048 characters.
fn read_table(raw: &[u8]) -> Result<Table> {
    let text = decode(raw, "utf-8")?;
    let sample: String = text.chars().take(2048).collect();
    let delimiter = if sample.matches(';').count() > sample.matches(',').count() {
        b';'
    } else {
        b','
    };
    Table::parse(&text, delimiter)
}

fn required<'a>(table: &Table, row: &'a csv::StringRecord, column: &str) -> &'a str {
    table.cell(row, column).unwrap_or("").trim()
}

fn iso_date(text: &str) -> Result<NaiveDate> {
    // `date.fromisoformat` is strict about zero padding, which chrono is not.
    let padded = text.len() == 10
        && text.is_char_boundary(4)
        && text.as_bytes()[4] == b'-'
        && text.as_bytes()[7] == b'-';
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()
        .filter(|_| padded)
        .ok_or_else(|| CollectError::invalid(format!("Invalid isoformat string: '{text}'")))
}

fn parse_invoice(table: &Table, row: &csv::StringRecord) -> Result<FactInvoice> {
    Ok(FactInvoice {
        invoice_no: required(table, row, "invoice_no").to_string(),
        customer_key: required(table, row, "customer_key").to_string(),
        date: iso_date(required(table, row, "date"))?,
        due_date: iso_date(required(table, row, "due_date"))?,
        amount: parse_amount_any(required(table, row, "amount"))?,
        residual: parse_amount_any(required(table, row, "residual"))?,
        status: "open".to_string(),
    })
}

/// Parse an invoice file.
pub fn load_invoices_bytes(raw: &[u8]) -> Result<Vec<FactInvoice>> {
    let table = read_table(raw)?;
    if table.rows.is_empty() {
        return Err(CollectError::invalid("invoice file is empty"));
    }
    let missing: Vec<String> = INVOICE_COLUMNS
        .iter()
        .filter(|c| !table.has(c))
        .map(|c| format!("invoices: missing column '{c}'"))
        .collect();
    if !missing.is_empty() {
        return Err(CollectError::Validation(missing));
    }
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for (n, row) in table.rows.iter().enumerate() {
        match parse_invoice(&table, row) {
            Ok(inv) => out.push(inv),
            Err(e) => problems.push(format!("invoices row {}: {e}", n + 2)),
        }
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(CollectError::Validation(problems))
    }
}

/// Parse an invoice file from disk.
pub fn load_invoices(path: &Path) -> Result<Vec<FactInvoice>> {
    load_invoices_bytes(&read_file(path)?)
}

/// Parse a customer file.
pub fn load_customers_bytes(raw: &[u8]) -> Result<Vec<DimCustomer>> {
    let table = read_table(raw)?;
    if table.rows.is_empty() {
        return Err(CollectError::invalid("customer file is empty"));
    }
    let missing: Vec<String> = CUSTOMER_COLUMNS
        .iter()
        .filter(|c| !table.has(c))
        .map(|c| format!("customers: missing column '{c}'"))
        .collect();
    if !missing.is_empty() {
        return Err(CollectError::Validation(missing));
    }
    Ok(table
        .rows
        .iter()
        .map(|row| DimCustomer {
            customer_key: required(&table, row, "customer_key").to_string(),
            name: required(&table, row, "name").to_string(),
            aliases: table
                .cell(row, "aliases")
                .unwrap_or("")
                .split('|')
                .filter(|a| !a.trim().is_empty())
                .map(str::to_owned)
                .collect(),
            r#ref: required(&table, row, "ref").to_string(),
            segment: String::new(),
        })
        .collect())
}

/// Parse a customer file from disk.
pub fn load_customers(path: &Path) -> Result<Vec<DimCustomer>> {
    load_customers_bytes(&read_file(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENERIC: &str = "date,label,amount,reference\n2026-11-01,VIREMENT FACTURE N 2026-0529,54500.00,OP1\n2026-11-01,VIREMENT FACTURE N 2026-0529,54500.00,OP1\n";

    #[test]
    fn statement_ids_hash_and_warnings() {
        let r = load_statement_bytes(GENERIC.as_bytes(), None, "s.csv").unwrap();
        assert_eq!(r.profile, "generic_csv");
        assert_eq!(r.file_hash, file_hash(GENERIC.as_bytes()));
        assert_eq!(r.file_hash.len(), 16);
        assert_eq!(r.lines.len(), 2);
        assert_eq!(r.lines[0].line_id, line_id(&r.file_hash, 0));
        assert_ne!(r.lines[0].line_id, r.lines[1].line_id);
        assert_eq!(r.lines[0].amount, 5_450_000);
        assert_eq!(r.lines[0].bank, "GENERIC");
        assert_eq!(r.lines[0].reference, "OP1");
        assert_eq!(
            r.warnings,
            ["rows 2 and 3 are identical; both kept (two payments?)"]
        );
    }

    #[test]
    fn semicolon_profile_debit_credit() {
        let text = "Date opération;Libellé;Débit;Crédit\n01/11/2026;VIR X;;75 500,00\n02/11/2026;FRAIS;1 200,50;\n";
        let (bytes, _, _) = encoding_rs::WINDOWS_1256.encode(text);
        let r = load_statement_bytes(&bytes, None, "s.csv").unwrap();
        assert_eq!(r.profile, "semicolon_fr");
        assert_eq!(r.lines[0].amount, 7_550_000);
        assert_eq!(r.lines[1].amount, -120_050);
        assert_eq!(r.lines[0].date.to_string(), "2026-11-01");
    }

    #[test]
    fn statement_problems() {
        let e = load_statement_bytes(
            b"date,label,amount,reference\nnope,x,1,\n2026-01-01,y,abc,\n",
            None,
            "s",
        )
        .unwrap_err();
        assert_eq!(
            e.to_string(),
            "row 2: bad date 'nope'; row 3: bad amount 'abc'"
        );
        let e = load_statement_bytes(b"date,label,amount,reference\n", None, "s").unwrap_err();
        assert_eq!(e.to_string(), "statement has no lines");
        let e = load_statement_bytes(b"date,label\n", Some("generic_csv"), "s").unwrap_err();
        assert_eq!(e.to_string(), "missing column 'amount' for profile generic_csv; missing column 'reference' for profile generic_csv");
        assert!(matches!(
            load_statement_bytes(b"x", Some("zzz"), "s"),
            Err(CollectError::UnknownProfile { .. })
        ));
    }

    #[test]
    fn invoices_and_customers() {
        let inv = "invoice_no,customer_key,date,due_date,amount,residual\n2026-0001,C1,2026-01-01,2026-02-01,\"1 000,50\",500.25\n";
        let v = load_invoices_bytes(inv.as_bytes()).unwrap();
        assert_eq!(
            (v[0].amount, v[0].residual, v[0].status.as_str()),
            (100_050, 50_025, "open")
        );
        let bad = "invoice_no,customer_key,date,due_date,amount,residual\nA,C1,2026-1-01,2026-02-01,1,1\n";
        assert!(load_invoices_bytes(bad.as_bytes())
            .unwrap_err()
            .to_string()
            .starts_with("invoices row 2:"));
        assert_eq!(
            load_invoices_bytes(b"invoice_no\n")
                .unwrap_err()
                .to_string(),
            "invoice file is empty"
        );
        assert!(load_invoices_bytes(b"invoice_no\nx\n")
            .unwrap_err()
            .to_string()
            .contains("missing column 'customer_key'"));

        let cust = "customer_key;name;aliases;ref\nC1; Acme ;A|B||;R1\n";
        let c = load_customers_bytes(cust.as_bytes()).unwrap();
        assert_eq!(
            (
                c[0].name.as_str(),
                c[0].aliases.clone(),
                c[0].r#ref.as_str()
            ),
            ("Acme", vec!["A".to_string(), "B".to_string()], "R1")
        );
        assert_eq!(
            load_customers_bytes(b"customer_key,name\n")
                .unwrap_err()
                .to_string(),
            "customer file is empty"
        );
    }
}
