//! Bank statement profiles (`matchpay/collect/profiles/*.yaml`), bundled into the binary.

use serde::Deserialize;
use serde_yaml::Mapping;

use crate::decode::{decode, first_line};
use crate::error::{CollectError, Result};

/// `(name, yaml)` of every bundled profile, sorted by name.
const BUNDLED: [(&str, &str); 2] = [
    ("generic_csv", include_str!("../profiles/generic_csv.yaml")),
    (
        "semicolon_fr",
        include_str!("../profiles/semicolon_fr.yaml"),
    ),
];

/// How one bank exports its statement.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Profile {
    /// Profile id.
    pub name: String,
    /// Bank name stamped on every line.
    pub bank: String,
    /// Preferred text encoding (`utf-8`, `cp1256`).
    pub encoding: String,
    /// Field delimiter (one ASCII character).
    pub delimiter: String,
    /// `strptime` date format (`%Y-%m-%d`, `%d/%m/%Y`).
    pub date_format: String,
    /// Decimal separator of amounts.
    pub decimal: String,
    /// Thousands separator of amounts (may be empty).
    pub thousands: String,
    /// Logical column -> header text, in file order.
    pub columns: Mapping,
}

impl Profile {
    /// Header text of the logical column `key` (`date`, `label`, `amount`, `debit`, `credit`, `reference`).
    pub fn column(&self, key: &str) -> Option<&str> {
        self.columns.get(key).and_then(|v| v.as_str())
    }

    /// Header texts of every mapped column, in profile order.
    pub fn column_names(&self) -> Vec<&str> {
        self.columns.values().filter_map(|v| v.as_str()).collect()
    }

    /// The delimiter as a byte (profiles use ASCII delimiters).
    pub fn delimiter_byte(&self) -> u8 {
        self.delimiter.bytes().next().unwrap_or(b',')
    }
}

/// Names of all bundled profiles, sorted.
pub fn list_profiles() -> Vec<&'static str> {
    BUNDLED.iter().map(|(n, _)| *n).collect()
}

/// Load a bundled profile by name.
pub fn load_profile(name: &str) -> Result<Profile> {
    let (_, yaml) =
        BUNDLED
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| CollectError::UnknownProfile {
                name: name.to_string(),
                available: list_profiles().join(", "),
            })?;
    serde_yaml::from_str(yaml).map_err(|source| CollectError::Profile {
        name: name.to_string(),
        source,
    })
}

/// Pick the profile whose expected header columns all appear in the first line of `raw`
/// (only the first 4096 bytes are inspected, as in Python).
pub fn detect_profile(raw: &[u8]) -> Result<String> {
    let head = &raw[..raw.len().min(4096)];
    for name in list_profiles() {
        let prof = load_profile(name)?;
        let text = decode(head, &prof.encoding)?;
        let header = first_line(&text);
        if prof.column_names().iter().all(|c| header.contains(c))
            && header.contains(prof.delimiter.as_str())
        {
            return Ok(name.to_string());
        }
    }
    Err(CollectError::invalid(
        "no bank profile matches this file's header; add one in matchpay/collect/profiles/",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_profiles_parse() {
        assert_eq!(list_profiles(), ["generic_csv", "semicolon_fr"]);
        let g = load_profile("generic_csv").unwrap();
        assert_eq!(
            (g.bank.as_str(), g.delimiter_byte(), g.column("amount")),
            ("GENERIC", b',', Some("amount"))
        );
        let s = load_profile("semicolon_fr").unwrap();
        assert_eq!(s.encoding, "cp1256");
        assert_eq!(s.column("debit"), Some("Débit"));
        assert_eq!(s.column("amount"), None);
        assert_eq!(s.thousands, " ");
        assert!(matches!(
            load_profile("nope"),
            Err(CollectError::UnknownProfile { .. })
        ));
    }

    #[test]
    fn detects_from_header() {
        assert_eq!(
            detect_profile(b"date,label,amount,reference\n2026-01-01,x,1,r").unwrap(),
            "generic_csv"
        );
        let (bytes, _, _) =
            encoding_rs::WINDOWS_1256.encode("Date opération;Libellé;Débit;Crédit\n");
        assert_eq!(detect_profile(&bytes).unwrap(), "semicolon_fr");
        assert!(detect_profile(b"a,b,c\n").is_err());
    }
}
