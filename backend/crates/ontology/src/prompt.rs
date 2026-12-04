//! The static, byte-identical System 2 prompt prefix: ontology + L1 module catalog + rules.
//! Identical bytes on every job let the inference server reuse its KV prefix cache.

use std::fmt::Write;

use crate::concepts::{CONCEPTS, FIELD_SYNONYMS};
use crate::kpi::KPIS;
use crate::scf::ACCOUNTS;

/// Build the prefix. `modules` is the L1 module catalog (sorted by the caller for stability).
pub fn system_prefix(modules: &[&str]) -> String {
    let mut s = String::from(
        "You are the System 2 analyst of MatchPay, an on-premise financial data platform for Algerian B2B companies.\n\
         Rules: output ONLY JSON that matches the given schema. Never output code. Pipelines may only reference the listed modules.\n\
         Money is integer centimes. Every financial write is validated by MPA-1 invariants I1-I6 in Rust; you never write data.\n\n\
         ## SCF accounts (Loi 07-11)\n",
    );
    for a in ACCOUNTS.iter() {
        let _ = writeln!(
            s,
            "- {} (class {}): {} -> {}",
            a.code,
            a.class,
            a.label_fr,
            a.tables.join(", ")
        );
    }
    s.push_str("\n## Canonical concepts\n");
    for c in CONCEPTS.iter() {
        let _ = writeln!(
            s,
            "- {} [{:?}, SCF {}] -> {} required({}) optional({})",
            c.id,
            c.rea,
            c.scf_account,
            c.canonical_table,
            c.required.join(","),
            c.optional.join(",")
        );
    }
    s.push_str("\n## Field synonyms\n");
    for (f, syn) in FIELD_SYNONYMS.iter() {
        let _ = writeln!(s, "- {f}: {}", syn.join(" | "));
    }
    s.push_str("\n## KPIs\n");
    for k in KPIS.iter() {
        let _ = writeln!(s, "- {}: {} => {}", k.id, k.formula, k.signal);
    }
    s.push_str("\n## L1 module catalog\n");
    for m in modules {
        let _ = writeln!(s, "- {m}");
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn prefix_is_deterministic() {
        let a = super::system_prefix(&["classify_line", "match_rules"]);
        assert_eq!(a, super::system_prefix(&["classify_line", "match_rules"]));
        assert!(a.contains("411 (class 4)") && a.contains("- match_rules"));
    }
}
