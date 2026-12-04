//! Invoice combinations inside one customer's open invoices (port of `combos.subset_sums`).

use matchpay_core::domain::FactInvoice;

/// Up to `limit` combinations (2+ invoices, at most `max_invoices`) whose residuals sum exactly to
/// `target`; the search visits at most `max_nodes` nodes. Combinations come in the order Python returns them.
pub fn subset_sums<'a>(
    invoices: impl IntoIterator<Item = &'a FactInvoice>,
    target: i64,
    max_invoices: usize,
    limit: usize,
    max_nodes: usize,
) -> Vec<Vec<&'a FactInvoice>> {
    let mut items: Vec<&FactInvoice> = invoices.into_iter().filter(|i| 0 < i.residual && i.residual <= target).collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.residual)); // stable, like Python's sorted
    let mut suffix = vec![0i64; items.len() + 1];
    for k in (0..items.len()).rev() {
        suffix[k] = suffix[k + 1] + items[k].residual;
    }
    let mut search = Search { items, suffix, out: Vec::new(), nodes: 0, limit, max_invoices, max_nodes };
    search.dfs(0, target, &mut Vec::new());
    search.out
}

struct Search<'a> {
    items: Vec<&'a FactInvoice>,
    suffix: Vec<i64>,
    out: Vec<Vec<&'a FactInvoice>>,
    nodes: usize,
    limit: usize,
    max_invoices: usize,
    max_nodes: usize,
}

impl<'a> Search<'a> {
    fn dfs(&mut self, start: usize, remaining: i64, chosen: &mut Vec<&'a FactInvoice>) {
        self.nodes += 1;
        if self.out.len() >= self.limit || self.nodes > self.max_nodes {
            return;
        }
        if remaining == 0 && chosen.len() >= 2 {
            self.out.push(chosen.clone());
            return;
        }
        if chosen.len() >= self.max_invoices || start >= self.items.len() || self.suffix[start] < remaining {
            return;
        }
        for k in start..self.items.len() {
            let r = self.items[k].residual;
            if r > remaining {
                continue;
            }
            chosen.push(self.items[k]);
            self.dfs(k + 1, remaining - r, chosen);
            chosen.pop();
            if self.out.len() >= self.limit {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn inv(no: &str, residual: i64) -> FactInvoice {
        let d = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap_or_default();
        FactInvoice { invoice_no: no.into(), customer_key: "C".into(), date: d, due_date: d, amount: residual, residual, status: "open".into() }
    }

    #[test]
    fn finds_exact_combination() {
        let invs = vec![inv("a", 500), inv("b", 300), inv("c", 200), inv("d", 900)];
        let s = subset_sums(&invs, 700, 6, 2, 200_000);
        assert_eq!(s.len(), 1);
        let nos: Vec<&str> = s[0].iter().map(|i| i.invoice_no.as_str()).collect();
        assert_eq!(nos, vec!["a", "c"]);
        assert!(subset_sums(&invs, 500, 6, 2, 200_000).iter().all(|c| c.len() >= 2));
        assert!(subset_sums(&invs, 1, 6, 2, 200_000).is_empty());
    }
}
