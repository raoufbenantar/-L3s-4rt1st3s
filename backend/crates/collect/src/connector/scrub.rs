//! Deterministic PII scrubber applied to every log and telemetry record BEFORE it is stored:
//! credentials, bearer tokens, JWTs, e-mails, Algerian phone numbers, 18-digit national
//! identification numbers and payment card numbers are masked with typed placeholders.

use once_cell::sync::Lazy;
use regex::Regex;

#[allow(clippy::expect_used)]
static RULES: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
    [
        (
            r"(?i)\b(password|passwd|pwd|secret|token|api[_-]?key|authorization)(\s*[=:]\s*)\S+",
            "$1$2<REDACTED>",
        ),
        (r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]+", "Bearer <REDACTED>"),
        (
            r"\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+",
            "<JWT>",
        ),
        (r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "<EMAIL>"),
        (r"\b\d{4}[ -]\d{4}[ -]\d{4}[ -]\d{4}\b|\b\d{16}\b", "<CARD>"),
        (r"\b\d{18}\b", "<NATIONAL_ID>"),
        (
            r"(?:\+213|\b00213|\b0)[ .-]?[5-7](?:[ .-]?\d{2}){4}\b",
            "<PHONE>",
        ),
    ]
    .into_iter()
    .map(|(p, r)| (Regex::new(p).expect("static regex"), r))
    .collect()
});

/// Mask personal data; returns the scrubbed text and the number of masks applied.
pub fn scrub(text: &str) -> (String, usize) {
    let mut out = text.to_string();
    let mut count = 0;
    for (re, replacement) in RULES.iter() {
        let n = re.find_iter(&out).count();
        if n > 0 {
            count += n;
            out = re.replace_all(&out, *replacement).into_owned();
        }
    }
    (out, count)
}

#[cfg(test)]
mod tests {
    use super::scrub;

    #[test]
    fn masks_credentials_and_personal_identifiers() {
        let (s, n) = scrub("login ok user=compta password=Hunter2! token: abc.def Authorization: Bearer eyJa.eyJb.sig");
        assert!(
            !s.contains("Hunter2") && !s.contains("abc.def") && !s.contains("eyJa"),
            "{s}"
        );
        assert!(n >= 3);
        let (s, _) = scrub("contact a.benali@example.dz tel 0551 23 45 67 or +213 661234567 NIN 109870123456789012");
        assert_eq!(
            s,
            "contact <EMAIL> tel <PHONE> or <PHONE> NIN <NATIONAL_ID>"
        );
        let (s, _) = scrub("card 4111 1111 1111 1111 paid 125000.00 DA invoice FA-2026-0001");
        assert_eq!(
            s, "card <CARD> paid 125000.00 DA invoice FA-2026-0001",
            "amounts and invoices survive"
        );
    }
}
