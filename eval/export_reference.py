"""Dump the Python engine's proposals (and features of every candidate pair) as the parity oracle
for the Rust engine.

    python -m eval.export_reference   -> backend/tests/fixtures/reference_<set>.json
"""
from __future__ import annotations

import copy
import json

from matchpay.extensions.bank_match import rules
from matchpay.extensions.bank_match.features import CustomerIndex, line_feature_rows
from matchpay.extensions.bank_match.model import MatchModel
from matchpay.extensions.bank_match.pipeline import ModelIdentifier, load_config
from matchpay.organize import normalize as nz
from matchpay.runner import run_processes

from .common import ROOT, load_dataset

SETS = ["demo", "demo2", "dev_A", "test_B", "test_C"]
OUT = ROOT / "backend" / "tests" / "fixtures"


def dump(name: str) -> dict:
    cfg, ver = load_config()
    ds = load_dataset(name)
    model = MatchModel.load()
    ident = ModelIdentifier(model, margin=cfg["matching"]["margin_top2"], min_p=cfg["matching"]["min_probability"],
                            k=cfg["matching"]["candidates_per_line"], near_twin_review=bool(cfg["matching"].get("near_twin_review")))
    lines = [copy.copy(l) for l in ds.lines]
    rr = run_processes(lines, ds.customers, ds.invoices, ident, cfg, ver)
    # features of every candidate pair, computed on the untouched invoice state (as score_model sees it after rules)
    index = CustomerIndex(ds.customers, ds.invoices)
    feats = {}
    for l in ds.lines[:60]:
        if rules.classify_line(l) != "customer_payment":
            continue
        feats[l.line_id] = {ck: [round(v, 10) for v in vec] for ck, vec, _ in line_feature_rows(l, index)}
    return {
        "set": name,
        "tokens": {l.line_id: list(nz.tokens(l.label_raw)) for l in ds.lines},
        "skeleton": {l.line_id: nz.skeleton(l.label_raw) for l in ds.lines},
        "features_first_60": feats,
        "proposals": [{"line_id": m.line_id, "customer_key": m.customer_key, "band": m.band, "method": m.method,
                       "confidence": round(m.confidence, 6), "flags": m.flags,
                       "allocations": [[a.invoice_no, a.amount] for a in m.allocations]} for m in rr.matches],
        "ledger_ok": rr.ledger_ok,
    }


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for s in SETS:
        d = dump(s)
        (OUT / f"reference_{s}.json").write_text(json.dumps(d, ensure_ascii=False))
        print(s, len(d["proposals"]), "proposals")


if __name__ == "__main__":
    main()
