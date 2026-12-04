//! Read-only Excel access through `calamine` (port of `discovery.xlsx_rows` / `xlsx_to_csv_bytes`).

use std::io::Cursor;
use std::path::Path;

use calamine::{
    open_workbook_auto, open_workbook_auto_from_rs, Data, DataType, Range, Reader, Sheets,
};

use crate::error::{CollectError, Result};

/// Where the workbook comes from.
pub enum Source<'a> {
    /// A file on disk.
    Path(&'a Path),
    /// An in-memory workbook.
    Bytes(&'a [u8]),
}

/// Cell text as Python's `discovery.xlsx_rows` renders it: empty for blank, `YYYY-MM-DD` for dates,
/// plain integers without a fraction, otherwise `str(value)`.
fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
        Data::Float(f) => f.to_string(),
        Data::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        Data::DateTime(_) => cell
            .as_datetime()
            .map_or_else(String::new, |d| d.format("%Y-%m-%d").to_string()),
        Data::Error(e) => e.to_string(),
    }
}

fn first_sheet<RS: std::io::Read + std::io::Seek>(mut wb: Sheets<RS>) -> Result<Range<Data>> {
    let excel = |e: &dyn std::fmt::Display| CollectError::Excel(e.to_string());
    let name = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| CollectError::Excel("workbook has no sheet".into()))?;
    wb.worksheet_range(&name).map_err(|e| excel(&e))
}

/// First sheet as text rows, padded so that row/column 0 is cell A1 (`max_rows` limits the output).
pub fn xlsx_rows(source: Source<'_>, max_rows: Option<usize>) -> Result<Vec<Vec<String>>> {
    let range = match source {
        Source::Path(p) => {
            first_sheet(open_workbook_auto(p).map_err(|e| CollectError::Excel(e.to_string()))?)?
        }
        Source::Bytes(b) => first_sheet(
            open_workbook_auto_from_rs(Cursor::new(b))
                .map_err(|e| CollectError::Excel(e.to_string()))?,
        )?,
    };
    let (row0, col0) = range
        .start()
        .map_or((0, 0), |(r, c)| (r as usize, c as usize));
    let limit = max_rows.unwrap_or(usize::MAX);
    let mut rows: Vec<Vec<String>> = Vec::new();
    for _ in 0..row0.min(limit) {
        rows.push(Vec::new());
    }
    for row in range.rows().take(limit.saturating_sub(row0)) {
        let mut out = vec![String::new(); col0];
        out.extend(row.iter().map(cell_text));
        rows.push(out);
    }
    Ok(rows)
}

/// First sheet as UTF-8 CSV bytes (CRLF, minimal quoting), skipping fully blank rows.
pub fn xlsx_to_csv_bytes(source: Source<'_>) -> Result<Vec<u8>> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    for row in xlsx_rows(source, None)? {
        if row.iter().any(|c| !c.trim().is_empty()) {
            writer
                .write_record(&row)
                .map_err(|e| CollectError::Excel(e.to_string()))?;
        }
    }
    writer
        .into_inner()
        .map_err(|e| CollectError::Excel(e.to_string()))
}
