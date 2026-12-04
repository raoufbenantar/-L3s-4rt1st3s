//! Online log template mining after Drain (He, Zhu, Zheng & Lyu, IEEE ICWS 2017).
//!
//! 1. Pre-processing masks known variables with typed placeholders (`<TS>`, `<UUID>`, `<IP>`,
//!    `<AMT>`, `<ENTITY>`, `<HEX>`, `<NUM>`).
//! 2. A fixed-depth tree routes a line by its token count, then by its first `depth - 2`
//!    tokens (tokens with digits route to the wildcard child).
//! 3. In the leaf, the group with the highest positional similarity `simSeq >= threshold`
//!    absorbs the line, and differing positions become `<*>`; otherwise a new group starts.
//!
//! Millions of raw lines collapse into a few hundred templates with small integer ids, which is
//! what System 1 classifies and what the process miner works on.

use std::collections::HashMap;

use once_cell::sync::Lazy;
use regex::Regex;

#[allow(clippy::expect_used)]
static MASKS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
    [
        (
            r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:[.,]\d+)?(?:Z|[+-]\d{2}:?\d{2})?",
            "<TS>",
        ),
        (r"\b\d{2}/\d{2}/\d{4}(?: \d{2}:\d{2}(?::\d{2})?)?", "<TS>"),
        (r"\b\d{2}:\d{2}:\d{2}(?:[.,]\d+)?\b", "<TS>"),
        (
            r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b",
            "<UUID>",
        ),
        (r"\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b", "<IP>"),
        (
            r"\b(?:FA|FAC|INV|BL|BC|CHQ|PAY|VIR)[-/]?\d[\w/-]*",
            "<ENTITY>",
        ),
        (r"\b\d{1,3}(?:[ .]\d{3})*[.,]\d{2}\b", "<AMT>"),
        (r"\b0x[0-9a-fA-F]+\b|\b[0-9a-fA-F]{12,}\b", "<HEX>"),
        (r"\b\d+\b", "<NUM>"),
    ]
    .into_iter()
    .map(|(p, r)| (Regex::new(p).expect("static regex"), r))
    .collect()
});

/// Mask variable parts of a raw line.
pub fn mask(line: &str) -> String {
    let mut s = line.trim().to_string();
    for (re, rep) in MASKS.iter() {
        s = re.replace_all(&s, *rep).into_owned();
    }
    s
}

/// One log group (template).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct LogGroup {
    /// Template id (dense, from 1).
    pub id: u32,
    /// Template tokens; `<*>` marks a variable position.
    pub template: Vec<String>,
    /// Lines absorbed.
    pub count: u64,
}

impl LogGroup {
    /// Template text.
    pub fn text(&self) -> String {
        self.template.join(" ")
    }
}

/// Drain parser state.
#[derive(Debug)]
pub struct Drain {
    depth: usize,
    threshold: f64,
    groups: Vec<LogGroup>,
    leaves: HashMap<(usize, Vec<String>), Vec<usize>>,
}

impl Default for Drain {
    fn default() -> Self {
        Self::new(4, 0.5)
    }
}

impl Drain {
    /// Parser with tree `depth` (>= 3) and similarity `threshold`.
    pub fn new(depth: usize, threshold: f64) -> Self {
        Self {
            depth: depth.max(3),
            threshold,
            groups: Vec::new(),
            leaves: HashMap::new(),
        }
    }

    /// Absorb a line; returns its group.
    pub fn add(&mut self, line: &str) -> &LogGroup {
        let tokens: Vec<String> = mask(line).split_whitespace().map(str::to_string).collect();
        let route: Vec<String> = tokens
            .iter()
            .take(self.depth - 2)
            .map(|t| {
                if t.chars().any(|c| c.is_ascii_digit()) {
                    "<*>".to_string()
                } else {
                    t.clone()
                }
            })
            .collect();
        let key = (tokens.len(), route);
        let leaf = self.leaves.entry(key).or_default();
        let mut best: Option<(usize, f64)> = None;
        for &gi in leaf.iter() {
            let sim = sim_seq(&self.groups[gi].template, &tokens);
            if sim >= self.threshold && best.map_or(true, |(_, b)| sim > b) {
                best = Some((gi, sim));
            }
        }
        let gi = match best {
            Some((gi, _)) => {
                let g = &mut self.groups[gi];
                for (t, n) in g.template.iter_mut().zip(&tokens) {
                    if t != n {
                        *t = "<*>".into();
                    }
                }
                g.count += 1;
                gi
            }
            None => {
                let gi = self.groups.len();
                self.groups.push(LogGroup {
                    id: gi as u32 + 1,
                    template: tokens,
                    count: 1,
                });
                leaf.push(gi);
                gi
            }
        };
        &self.groups[gi]
    }

    /// All templates.
    pub fn groups(&self) -> &[LogGroup] {
        &self.groups
    }
}

/// Fraction of positions where the template equals the line (wildcards do not count).
fn sim_seq(template: &[String], tokens: &[String]) -> f64 {
    if template.is_empty() {
        return 1.0;
    }
    let same = template
        .iter()
        .zip(tokens)
        .filter(|(t, n)| t == n && t.as_str() != "<*>")
        .count();
    same as f64 / template.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_typed_variables() {
        assert_eq!(
            mask("2026-11-05 09:12:44,123 INFO payment PAY-2026-0042 of 125 000,00 DA by 10.0.0.7 id 77"),
            "<TS> INFO payment <ENTITY> of <AMT> DA by <IP> id <NUM>"
        );
    }

    #[test]
    fn collapses_many_lines_into_few_templates() {
        let mut d = Drain::default();
        for i in 0..1000 {
            d.add(&format!(
                "2026-11-05 09:{:02}:00 INFO user comptable{} saved account.payment {}",
                i % 60,
                i % 3,
                1000 + i
            ));
            d.add(&format!(
                "2026-11-05 10:{:02}:00 WARNING export file releve_{}.csv took {} ms",
                i % 60,
                i,
                i * 3
            ));
        }
        assert_eq!(
            d.groups().len(),
            2,
            "{:?}",
            d.groups().iter().map(LogGroup::text).collect::<Vec<_>>()
        );
        assert!(d.groups()[0].text().contains("<*>"));
        assert_eq!(d.groups().iter().map(|g| g.count).sum::<u64>(), 2000);
    }
}
