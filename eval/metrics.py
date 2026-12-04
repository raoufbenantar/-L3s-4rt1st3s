"""Scoring of pipeline output against ground truth (customer-payment lines only)."""
from __future__ import annotations

from collections import defaultdict

from scipy.stats import beta

from .common import PAYMENT_KINDS, Dataset


def upper95(errors: int, n: int) -> float:
    """One-sided 95% Clopper-Pearson upper bound on the error rate (= ~3/n when errors == 0)."""
    if n == 0:
        return 1.0
    if errors >= n:
        return 1.0
    return float(beta.ppf(0.95, errors + 1, n - errors))


def _alloc_ok(m, t) -> bool:
    got = sorted((a.invoice_no, a.amount) for a in m.allocations)
    want = sorted(zip(t.invoices, t.allocations))
    return got == want


def score(ds: Dataset, matches: list) -> dict:
    by_line = {m.line_id: m for m in matches}
    rows = []
    for l in ds.lines:
        t = ds.truth[l.line_id]
        if t.kind not in PAYMENT_KINDS:
            continue
        m = by_line[l.line_id]
        rows.append(dict(kind=t.kind, family=t.family or "-", label=l.label_raw, truth=t.customer_key,
                         got=m.customer_key, band=m.band, method=m.method or "-",
                         cust_ok=m.customer_key == t.customer_key, alloc_ok=_alloc_ok(m, t) and m.customer_key == t.customer_key,
                         amount=l.amount, twin=t.twin))

    def agg(rs):
        n = len(rs)
        conf = [r for r in rs if r["band"] == "confident"]
        c_err = sum(not r["cust_ok"] for r in conf)
        a_err = sum(not r["alloc_ok"] for r in conf)
        prop = [r for r in rs if r["got"]]
        return dict(
            n=n, confident=len(conf), coverage=len(conf) / n if n else 0.0,
            cust_precision=(len(conf) - c_err) / len(conf) if conf else None, cust_errors=c_err,
            cust_err_upper95=upper95(c_err, len(conf)) if conf else None,
            alloc_precision=(len(conf) - a_err) / len(conf) if conf else None, alloc_errors=a_err,
            review=sum(r["band"] == "review" for r in rs), unmatched=sum(r["band"] == "unmatched" for r in rs),
            proposal_cust_correct=sum(r["cust_ok"] for r in rs) / n if n else 0.0,
            proposal_full_correct=sum(r["alloc_ok"] for r in rs) / n if n else 0.0,
            proposed=len(prop),
            da_total=sum(r["amount"] for r in rs) / 100,
            da_confident_correct=sum(r["amount"] for r in conf if r["alloc_ok"]) / 100,
        )

    out = dict(overall=agg(rows), by_kind={}, by_family={}, errors=[r for r in rows if r["band"] == "confident" and not r["cust_ok"]])
    groups = defaultdict(list)
    fams = defaultdict(list)
    for r in rows:
        groups[r["kind"]].append(r)
        fams[r["family"]].append(r)
    for k in PAYMENT_KINDS:
        out["by_kind"][k] = agg(groups[k])
    for f in sorted(fams):
        out["by_family"][f] = agg(fams[f])
    no_ref = [r for r in rows if r["kind"] != "ref_in_label"]
    out["no_reference"] = agg(no_ref)
    amb = groups["ambiguous"]
    out["ambiguous_abstained"] = sum(r["band"] != "confident" for r in amb) / len(amb) if amb else None
    return out
