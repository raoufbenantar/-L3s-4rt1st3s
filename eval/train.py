"""Train the customer-identification model on set A and choose every threshold on set A only.

    python -m eval.train          -> models/bank_match.joblib + eval/thresholds.json
"""
from __future__ import annotations

import json
import time

import numpy as np
from sklearn.model_selection import GroupKFold

from matchpay.extensions.bank_match import rules
from matchpay.extensions.bank_match.features import CustomerIndex, line_feature_rows
from matchpay.extensions.bank_match.model import MatchModel
from matchpay.extensions.bank_match.pipeline import BankMatch, load_config

from .baselines import FuzzyAmount, FuzzyName
from .common import PAYMENT_KINDS, ROOT, load_dataset
from .metrics import score

TARGET_PRECISION = 0.99
GRID = [round(x, 2) for x in np.arange(0.50, 1.0001, 0.01)]


def build_rows(ds):
    index = CustomerIndex(ds.customers, ds.invoices)
    X, y, groups, line_of = [], [], [], []
    missed = 0
    for l in ds.lines:
        t = ds.truth[l.line_id]
        if t.kind not in PAYMENT_KINDS or rules.classify_line(l) != "customer_payment":
            continue
        rows = line_feature_rows(l, index)
        if t.customer_key not in [r[0] for r in rows]:
            missed += 1
        for ck, vec, _ in rows:
            X.append(vec)
            y.append(int(ck == t.customer_key))
            groups.append(t.customer_key)
            line_of.append((l.line_id, ck))
    return np.array(X), np.array(y), np.array(groups), line_of, missed


def choose_theta(X, y, groups, line_of, margin):
    """Out-of-fold calibrated probabilities (split by customer), then the lowest theta whose
    confident decisions reach TARGET_PRECISION on set A."""
    oof = np.zeros(len(y))
    for tr, va in GroupKFold(n_splits=5).split(X, y, groups):
        m = MatchModel().fit(X[tr], y[tr])
        oof[va] = m.proba(X[va])
    per_line: dict[str, list[tuple[float, int]]] = {}
    for (lid, _ck), p, lab in zip(line_of, oof, y):
        per_line.setdefault(lid, []).append((p, lab))
    decisions = []
    for lid, lst in per_line.items():
        lst.sort(key=lambda t: -t[0])
        p1, ok = lst[0]
        p2 = lst[1][0] if len(lst) > 1 else 0.0
        decisions.append((p1, p1 - p2, ok))
    table = []
    for th in GRID:
        conf = [ok for p1, gap, ok in decisions if p1 >= th and gap >= margin]
        prec = sum(conf) / len(conf) if conf else 1.0
        table.append((th, len(conf), prec))
    chosen = next((th for th, n, prec in table if prec >= TARGET_PRECISION and n > 0), 0.99)
    return chosen, table, len(per_line)


def tune_baseline(ds, make, cfg, ver):
    best = None
    for tau in [round(x, 2) for x in np.arange(0.60, 1.0001, 0.02)]:
        res = score(ds, BankMatch(ds.customers, ds.invoices, make(tau), cfg, ver).run(_fresh(ds)))
        no_ref = res["no_reference"]
        prec = no_ref["cust_precision"] if no_ref["cust_precision"] is not None else 1.0
        if prec >= TARGET_PRECISION:
            best = (tau, no_ref["coverage"], prec)
            break
    return best or (1.0, 0.0, None)


def _fresh(ds):
    import copy
    return [copy.copy(l) for l in ds.lines]


def main():
    t0 = time.time()
    cfg, ver = load_config()
    margin = cfg["matching"]["margin_top2"]
    ds = load_dataset("dev_A")
    X, y, groups, line_of, missed = build_rows(ds)
    print(f"set A: {len(set(l for l, _ in line_of))} lines, {len(y)} candidate pairs, {y.sum()} positives, "
          f"true customer outside candidate list for {missed} lines")
    theta, table, n_lines = choose_theta(X, y, groups, line_of, margin)
    print(f"model theta chosen on set A (out-of-fold, split by customer): {theta}")
    model = MatchModel(theta=theta, margin=margin).fit(X, y)
    model.meta = dict(trained_on="dev_A", pairs=int(len(y)), lines=n_lines, blocking_misses=missed,
                      target_precision=TARGET_PRECISION, theta_table=[(a, b, round(c, 4)) for a, b, c in table],
                      trained_at=time.strftime("%Y-%m-%dT%H:%M:%S"))
    model.save()
    b2 = tune_baseline(ds, lambda t: FuzzyName(t), cfg, ver)
    b3 = tune_baseline(ds, lambda t: FuzzyAmount(t), cfg, ver)
    print(f"B2 fuzzy tau={b2[0]} (dev coverage {b2[1]:.2f}), B3 fuzzy+amount tau={b3[0]} (dev coverage {b3[1]:.2f})")
    out = dict(model_theta=theta, margin=margin, B2_tau=b2[0], B3_tau=b3[0], target_precision=TARGET_PRECISION,
               chosen_on="dev_A only", blocking_misses_dev=missed)
    (ROOT / "eval" / "thresholds.json").write_text(json.dumps(out, indent=2))
    print(f"done in {time.time() - t0:.1f}s")


if __name__ == "__main__":
    main()
