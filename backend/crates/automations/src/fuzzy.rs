//! Fuzzy string scorers (port of `backend/tools/fuzzy_spec.py`, identical to rapidfuzz).
//!
//! All lengths and indices are in Unicode scalar values (`char`), like Python `str`. Scores of
//! `token_set_ratio` and `partial_ratio` are in `[0, 100]`; `jaro_winkler` is in `[0, 1]`.

use std::collections::BTreeSet;

/// Length of the longest common subsequence.
fn lcs(a: &[char], b: &[char]) -> usize {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let mut prev = vec![0usize; b.len() + 1];
    let mut cur = vec![0usize; b.len() + 1];
    for ca in a {
        cur[0] = 0;
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = if ca == cb {
                prev[j] + 1
            } else {
                prev[j + 1].max(cur[j])
            };
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Indel distance (insertions + deletions).
fn indel(a: &[char], b: &[char]) -> usize {
    a.len() + b.len() - 2 * lcs(a, b)
}

/// Normalised indel similarity in `[0, 1]`.
fn norm_sim(a: &[char], b: &[char]) -> f64 {
    let s = a.len() + b.len();
    if s == 0 {
        1.0
    } else {
        1.0 - indel(a, b) as f64 / s as f64
    }
}

fn norm_distance(dist: usize, lensum: usize) -> f64 {
    if lensum == 0 {
        100.0
    } else {
        100.0 - (100 * dist) as f64 / lensum as f64
    }
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// rapidfuzz `fuzz.token_set_ratio`.
pub fn token_set_ratio(s1: &str, s2: &str) -> f64 {
    let ta: BTreeSet<&str> = s1.split_whitespace().collect();
    let tb: BTreeSet<&str> = s2.split_whitespace().collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter: Vec<&str> = ta.intersection(&tb).copied().collect();
    let ab: Vec<&str> = ta.difference(&tb).copied().collect();
    let ba: Vec<&str> = tb.difference(&ta).copied().collect();
    if !inter.is_empty() && (ab.is_empty() || ba.is_empty()) {
        return 100.0;
    }
    let ab_j = chars(&ab.join(" "));
    let ba_j = chars(&ba.join(" "));
    let sect_len = if inter.is_empty() {
        0
    } else {
        inter.iter().map(|t| t.chars().count()).sum::<usize>() + inter.len() - 1
    };
    let sep = usize::from(sect_len != 0);
    let sect_ab = sect_len + sep + ab_j.len();
    let sect_ba = sect_len + sep + ba_j.len();
    let result = norm_distance(indel(&ab_j, &ba_j), sect_ab + sect_ba);
    if sect_len == 0 {
        return result;
    }
    let r_ab = norm_distance(sep + ab_j.len(), sect_len + sect_ab);
    let r_ba = norm_distance(sep + ba_j.len(), sect_len + sect_ba);
    result.max(r_ab).max(r_ba)
}

fn partial_impl(s1: &[char], s2: &[char]) -> f64 {
    let (l1, l2) = (s1.len(), s2.len());
    let set: BTreeSet<char> = s1.iter().copied().collect();
    let mut best = 0.0f64;
    for i in 1..l1 {
        if set.contains(&s2[i - 1]) {
            best = best.max(norm_sim(s1, &s2[..i]));
        }
    }
    for i in 0..l2.saturating_sub(l1) {
        if set.contains(&s2[i + l1 - 1]) {
            best = best.max(norm_sim(s1, &s2[i..i + l1]));
        }
    }
    for i in l2.saturating_sub(l1)..l2 {
        if set.contains(&s2[i]) {
            best = best.max(norm_sim(s1, &s2[i..]));
        }
    }
    best
}

/// rapidfuzz `fuzz.partial_ratio`.
pub fn partial_ratio(s1: &str, s2: &str) -> f64 {
    let (mut a, mut b) = (chars(s1), chars(s2));
    if a.is_empty() && b.is_empty() {
        return 100.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a.len() > b.len() {
        std::mem::swap(&mut a, &mut b);
    }
    let mut best = partial_impl(&a, &b);
    if best != 1.0 && a.len() == b.len() {
        best = best.max(partial_impl(&b, &a));
    }
    best * 100.0
}

/// rapidfuzz `JaroWinkler.similarity` (prefix weight 0.1).
pub fn jaro_winkler(s1: &str, s2: &str) -> f64 {
    const PW: f64 = 0.1;
    let (a, b) = (chars(s1), chars(s2));
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (l1, l2) = (a.len(), b.len());
    let bound = (l1.max(l2) / 2).saturating_sub(1);
    let mut m1 = vec![false; l1];
    let mut m2 = vec![false; l2];
    let mut m = 0usize;
    for (i, c) in a.iter().enumerate() {
        let lo = i.saturating_sub(bound);
        let hi = l2.min(i + bound + 1);
        for j in lo..hi {
            if !m2[j] && b[j] == *c {
                m1[i] = true;
                m2[j] = true;
                m += 1;
                break;
            }
        }
    }
    let mut sim = if m == 0 {
        0.0
    } else {
        let (mut t, mut k) = (0usize, 0usize);
        for i in 0..l1 {
            if m1[i] {
                while !m2[k] {
                    k += 1;
                }
                if a[i] != b[k] {
                    t += 1;
                }
                k += 1;
            }
        }
        t /= 2;
        let mf = m as f64;
        (mf / l1 as f64 + mf / l2 as f64 + (m - t) as f64 / mf) / 3.0
    };
    if sim > 0.7 {
        let p = a
            .iter()
            .zip(b.iter())
            .take(4)
            .take_while(|(x, y)| x == y)
            .count();
        sim += p as f64 * PW * (1.0 - sim);
    }
    sim
}

/// rapidfuzz `process.extract(query, choices, scorer, limit)`: `(score, index)` pairs ordered by
/// score descending, ties by original index ascending.
pub fn extract(
    query: &str,
    choices: &[String],
    scorer: fn(&str, &str) -> f64,
    limit: usize,
) -> Vec<(f64, usize)> {
    let mut scored: Vec<(f64, usize)> = choices
        .iter()
        .enumerate()
        .map(|(i, c)| (scorer(query, c), i))
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    scored.truncate(limit);
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn token_set_ratio_cases() {
        close(token_set_ratio("sarl atlas", "atlas"), 100.0);
        close(token_set_ratio("", "atlas"), 0.0);
        close(
            token_set_ratio("sarl atlas negoce", "atlas sarl nord"),
            81.25,
        );
        close(
            token_set_ratio("ets benali ahmed", "benali mohamed"),
            73.33333333333333,
        );
        close(token_set_ratio("abc def", "xyz"), 0.0);
    }

    #[test]
    fn partial_ratio_cases() {
        close(partial_ratio("", ""), 100.0);
        close(partial_ratio("abc", ""), 0.0);
        close(partial_ratio("abcd", "xxabcdxx"), 100.0);
        close(
            partial_ratio("sarl atlas negoce", "atlas sarl nord"),
            59.25925925925925,
        );
        close(
            partial_ratio("ets benali ahmed", "benali mohamed"),
            84.61538461538461,
        );
    }

    #[test]
    fn jaro_winkler_cases() {
        close(jaro_winkler("martha", "marhta"), 0.9611111111111111);
        close(jaro_winkler("", ""), 1.0);
        close(jaro_winkler("a", ""), 0.0);
        close(jaro_winkler("abc", "xyz"), 0.0);
        close(
            jaro_winkler("sarl atlas negoce", "atlas sarl nord"),
            0.7489190548014077,
        );
    }

    #[test]
    fn unicode_lengths_are_scalar_values() {
        // Arabic and accented text: byte lengths differ from char lengths.
        close(token_set_ratio("شركة الأطلس", "الأطلس"), 100.0);
        close(partial_ratio("الأطلس", "شركة الأطلس للتجارة"), 100.0);
        close(jaro_winkler("société", "societe"), 0.8857142857142858);
        close(
            jaro_winkler("societe generale", "société générale"),
            0.8666666666666667,
        );
        close(
            token_set_ratio("societe generale", "société générale"),
            75.0,
        );
        close(partial_ratio("societe generale", "société générale"), 75.0);
    }

    #[test]
    fn extract_orders_ties_by_index() {
        let choices: Vec<String> = ["atlas", "atlas sarl", "zeta", "atlas"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let r = extract("atlas", &choices, token_set_ratio, 3);
        assert_eq!(r.iter().map(|x| x.1).collect::<Vec<_>>(), vec![0, 1, 3]);
    }
}
