//! Text decoding and line splitting with Python semantics (`bytes.decode`, `str.splitlines`).

use crate::error::{CollectError, Result};

/// Strict decode of `raw` with one named encoding; `None` when the bytes are not valid in it.
/// Names follow Python: `utf-8` (BOM kept), `utf-8-sig` (BOM stripped), `cp1256`, `latin-1`.
fn decode_with(raw: &[u8], encoding: &str) -> Option<String> {
    match encoding {
        "utf-8" => std::str::from_utf8(raw).ok().map(str::to_owned),
        "utf-8-sig" => std::str::from_utf8(raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw))
            .ok()
            .map(str::to_owned),
        "cp1256" => encoding_rs::WINDOWS_1256
            .decode_without_bom_handling_and_without_replacement(raw)
            .map(|c| c.into_owned()),
        "latin-1" => Some(raw.iter().map(|&b| char::from(b)).collect()),
        _ => None,
    }
}

/// Try `preferred`, then `utf-8-sig`, `cp1256`, `latin-1` (Python `csv_loader._decode`).
pub fn decode(raw: &[u8], preferred: &str) -> Result<String> {
    [preferred, "utf-8-sig", "cp1256", "latin-1"]
        .iter()
        .find_map(|enc| decode_with(raw, enc))
        .ok_or_else(|| CollectError::invalid("file encoding not recognised"))
}

/// First line of `text` using Python's `str.splitlines` separators; empty when there is none.
pub fn first_line(text: &str) -> &str {
    let end = text
        .find(|c: char| {
            matches!(
                c,
                '\n' | '\r'
                    | '\x0b'
                    | '\x0c'
                    | '\x1c'
                    | '\x1d'
                    | '\x1e'
                    | '\u{85}'
                    | '\u{2028}'
                    | '\u{2029}'
            )
        })
        .unwrap_or(text.len());
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_through_encodings() {
        assert_eq!(decode("é".as_bytes(), "utf-8").unwrap(), "é");
        // 0xE9 is not UTF-8; cp1256 maps it to 'é'.
        assert_eq!(decode(&[0xE9], "utf-8").unwrap(), "é");
        // BOM is kept by the preferred utf-8 decode, stripped by the utf-8-sig fallback.
        assert_eq!(
            decode(&[0xEF, 0xBB, 0xBF, b'a'], "utf-8").unwrap(),
            "\u{feff}a"
        );
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a'], "utf-8-sig").unwrap(), "a");
    }

    #[test]
    fn first_line_splits_like_python() {
        assert_eq!(first_line("a;b\r\nc"), "a;b");
        assert_eq!(first_line("abc"), "abc");
        assert_eq!(first_line(""), "");
        assert_eq!(first_line("\nx"), "");
    }
}
