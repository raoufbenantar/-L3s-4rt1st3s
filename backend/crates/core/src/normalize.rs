//! Arabic/Latin name normalization for Algerian bank labels: exact port of
//! `matchpay/organize/normalize.py`.
//!
//! Three representations are produced for a name or label:
//! * [`clean`]: upper-case Latin tokens, accents stripped, Arabic transliterated, banking noise
//!   and legal forms removed, given names canonicalized.
//! * [`tokens`]: the tokens of `clean` (particles BEN/BOU/AIT/OULD/EL joined to the next token).
//! * [`skeleton`]: consonant skeleton per token (vowels dropped, digraphs unified), the bridge
//!   between محمد and MOHAMED (both -> MHMD).
//!
//! All lengths and indices are Unicode scalar values, matching Python `str` semantics.

use std::collections::{HashMap, HashSet};

use once_cell::sync::Lazy;
use regex::Regex;
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

use crate::money::is_py_space;
use crate::normalize_tables as tables;

/// Python `\s` as a regex character-class body (differs slightly from Rust's `\s`).
const PY_SPACE: &str = r"\t\n\x0b\x0c\r\x1c-\x1f \x{85}\x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}";

static AR_ORTHO: Lazy<HashMap<char, char>> =
    Lazy::new(|| tables::AR_ORTHO.iter().copied().collect());
static AR_TO_LATIN: Lazy<HashMap<char, &'static str>> =
    Lazy::new(|| tables::AR_TO_LATIN.iter().copied().collect());
static AR_WORDS: Lazy<HashMap<&'static str, &'static str>> =
    Lazy::new(|| tables::AR_WORDS.iter().copied().collect());
static AR_NOISE: Lazy<HashSet<&'static str>> =
    Lazy::new(|| tables::AR_NOISE.iter().copied().collect());
static NOISE: Lazy<HashSet<&'static str>> =
    Lazy::new(|| tables::NOISE_TOKENS.iter().copied().collect());
static PARTICLES: Lazy<HashSet<&'static str>> =
    Lazy::new(|| tables::PARTICLES.iter().copied().collect());
/// Variant spelling -> canonical given name (`_CANON`); later table entries win on duplicates.
static CANON: Lazy<HashMap<&'static str, &'static str>> = Lazy::new(|| {
    let mut m = HashMap::new();
    for (canon, variants) in tables::GIVEN_NAME_CANON {
        for v in *variants {
            m.insert(*v, *canon);
        }
    }
    m
});

static INITIAL_DOT: Lazy<Regex> = Lazy::new(|| {
    // Literal pattern: a failure here is a programming error caught by the unit tests.
    Regex::new(&format!(r"\b([A-Z])\.[{PY_SPACE}]*")).expect("static regex")
});
static NON_ALNUM: Lazy<Regex> = Lazy::new(|| Regex::new(r"[^A-Z0-9 ]+").expect("static regex"));
static INVOICE_REF: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&format!(
        r"(?i)\b(?:FA|FACT|FACTURE|FAC|FCT|INV)?[{PY_SPACE}\-/:N°O.]*((?:20\d{{2}})[\-/ ]?\d{{3,5}})\b"
    ))
    .expect("static regex")
});
static CHEQUE_NO: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&format!(
        r"(?i)\b(?:CHQ|CHEQUE|CH)[{PY_SPACE}]*(?:N[°O]?\.?[{PY_SPACE}]*)?(\d{{6,8}})\b"
    ))
    .expect("static regex")
});

fn is_diacritic(c: char) -> bool {
    matches!(c, '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6ed}' | '\u{640}')
}

fn is_arabic_char(c: char) -> bool {
    matches!(c, '\u{600}'..='\u{6ff}')
}

/// True when `text` contains a character of the Arabic block U+0600..U+06FF.
pub fn has_arabic(text: &str) -> bool {
    text.chars().any(is_arabic_char)
}

fn arabic_word_to_latin(word: &str) -> String {
    let word: String = word
        .chars()
        .filter(|c| !is_diacritic(*c))
        .map(|c| *AR_ORTHO.get(&c).unwrap_or(&c))
        .collect();
    if AR_NOISE.contains(word.as_str()) {
        return String::new();
    }
    if let Some(w) = AR_WORDS.get(word.as_str()) {
        return (*w).to_string();
    }
    let mut prefix = "";
    let mut body: &str = &word;
    if word.starts_with("ال") && word.chars().count() > 3 {
        // definite article
        prefix = "EL";
        body = &word["ال".len()..];
    }
    let mut out = String::from(prefix);
    for (i, ch) in body.chars().enumerate() {
        let mut lat = AR_TO_LATIN.get(&ch).copied().unwrap_or("");
        if ch == 'ا' && i > 0 {
            lat = "A";
        }
        if ch == 'و' && i == 0 {
            lat = "W";
        }
        if ch == 'ي' && i == 0 {
            lat = "Y";
        }
        out.push_str(lat);
    }
    out
}

/// Transliterate the Arabic words of `text` word by word; Latin words pass through unchanged.
pub fn transliterate_arabic(text: &str) -> String {
    let parts: Vec<String> = text
        .split(is_py_space)
        .filter(|p| !p.is_empty())
        .map(|tok| {
            if has_arabic(tok) {
                arabic_word_to_latin(tok)
            } else {
                tok.to_string()
            }
        })
        .filter(|p| !p.is_empty())
        .collect();
    parts.join(" ")
}

/// Strip combining marks after NFKD decomposition (`ÉLIE` -> `ELIE`).
pub fn strip_accents(text: &str) -> String {
    text.nfkd()
        .filter(|c| canonical_combining_class(*c) == 0)
        .collect()
}

fn canon(w: &str) -> String {
    CANON
        .get(w)
        .map_or_else(|| w.to_string(), |c| (*c).to_string())
}

/// Clean, canonical tokens of a name or bank label (numbers removed).
pub fn tokens(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let t = strip_accents(&transliterate_arabic(text)).to_uppercase();
    let t = t.replace(['\'', '’'], "");
    let t = INITIAL_DOT.replace_all(&t, "$1 ").into_owned(); // "A.KADER" -> "A KADER"
    let t = NON_ALNUM.replace_all(&t, " ");
    let raw: Vec<&str> = t
        .split_whitespace()
        .filter(|w| !w.bytes().any(|b| b.is_ascii_digit()))
        .collect();
    let mut out: Vec<String> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let w = raw[i];
        let nxt = raw.get(i + 1).copied();
        if (w == "A" || w == "AE") && nxt == Some("KADER") {
            // A.KADER -> ABDELKADER
            out.push("ABDELKADER".to_string());
            i += 2;
            continue;
        }
        if NOISE.contains(w) {
            i += 1;
            continue;
        }
        let mut w = canon(w);
        if w == "AL" {
            w = "EL".to_string();
        }
        if w == "B" && nxt.is_some_and(|n| !NOISE.contains(n)) {
            // B ALI -> BENALI
            w = "BEN".to_string();
        }
        if w == "ABDEL" {
            if let Some(n) = nxt {
                // ABDEL KADER -> ABDELKADER
                out.push(canon(&format!("ABDEL{n}")));
                i += 2;
                continue;
            }
        }
        if PARTICLES.contains(w.as_str()) {
            if let Some(n) = nxt.filter(|n| !NOISE.contains(n)) {
                // BEN ALI -> BENALI, EL HADJ -> ELHADJ
                let joined = format!("{w}{}", canon(n));
                out.push(canon(&joined));
                i += 2;
                continue;
            }
        }
        out.push(w);
        i += 1;
    }
    out
}

/// Tokens joined by single spaces.
pub fn clean(text: &str) -> String {
    tokens(text).join(" ")
}

/// Consonant skeleton of one token: MOHAMED -> MHMD, ABDELKADER -> BDLKDR.
pub fn skeleton_token(tok: &str) -> String {
    let mut t = tok.to_string();
    for (a, b) in tables::DIGRAPHS {
        t = t.replace(a, b);
    }
    if t.starts_with("EL") && t.chars().count() > 4 {
        // the article carries no identity
        t = t.chars().skip(2).collect();
    }
    let mut out = String::with_capacity(t.len());
    let mut last: Option<char> = None;
    for c in t
        .chars()
        .filter(|c| !matches!(c, 'A' | 'E' | 'I' | 'O' | 'U' | 'Y'))
    {
        // collapse doubles: MHMMD -> MHMD
        if last != Some(c) {
            out.push(c);
        }
        last = Some(c);
    }
    out
}

/// Space-joined skeletons of the tokens of `text` (empty skeletons dropped).
pub fn skeleton(text: &str) -> String {
    tokens(text)
        .iter()
        .map(|t| skeleton_token(t))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Order-free key for exact comparison: sorted canonical tokens.
pub fn name_key(text: &str) -> String {
    let mut t = tokens(text);
    t.sort();
    t.join(" ")
}

/// Candidate invoice numbers in a label, normalized to `YYYY-NNNN`.
pub fn extract_invoice_refs(label: &str) -> Vec<String> {
    INVOICE_REF
        .captures_iter(label)
        .map(|m| {
            let digits: String = m[1].chars().filter(|c| c.is_ascii_digit()).collect();
            let (year, num) = digits.split_at(4.min(digits.len()));
            format!("{year}-{:04}", num.parse::<u32>().unwrap_or(0))
        })
        .collect()
}

/// First cheque number (6 to 8 digits after CHQ/CHEQUE/CH) in a label, or `""`.
pub fn extract_cheque_no(label: &str) -> String {
    CHEQUE_NO
        .captures(label)
        .map_or_else(String::new, |m| m[1].to_string())
}
