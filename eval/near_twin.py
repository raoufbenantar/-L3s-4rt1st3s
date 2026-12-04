"""Decision D-13: does the near-twin rule help on a FRESH set C (seed frozen before the rule was written)?

    python -m eval.near_twin   -> eval/near_twin_C.md
Set B was used to *find* the problem, so B cannot judge the fix. Set C decides.
"""
from __future__ import annotations

import copy
import json

from matchpay.extensions.bank_match.model import MatchModel
from matchpay.extensions.bank_match.pipeline import BankMatch, ModelIdentifier, load_config

from .common import ROOT, load_dataset
from .metrics import score


def run(set_name: str, rule: bool) -> dict:
    cfg, ver = load_config()
    th = json.loads((ROOT / "eval" / "thresholds.json").read_text())
    ds = load_dataset(set_name)
    ident = ModelIdentifier(MatchModel.load(), margin=th["margin"], near_twin_review=rule)
    return score(ds, BankMatch(ds.customers, ds.invoices, ident, cfg, ver).run([copy.copy(l) for l in ds.lines]))


def pct(x):
    return "—" if x is None else f"{100 * x:.1f}%"


def main():
    rows = []
    out = {}
    for s in ("test_C", "test_B"):
        for rule in (False, True):
            r = run(s, rule)
            out[f"{s}:{rule}"] = r
            for scope in ("overall", "no_reference"):
                a = r[scope]
                rows.append(f"| {s} | {'with rule' if rule else 'without'} | {scope} | {a['n']} | {pct(a['coverage'])} | "
                            f"{a['cust_errors']} / {a['confident']} | {pct(a['cust_err_upper95'])} | {pct(r['ambiguous_abstained'])} |")
    c0, c1 = out["test_C:False"]["no_reference"], out["test_C:True"]["no_reference"]
    adopt = c1["cust_errors"] < c0["cust_errors"] and (c0["coverage"] - c1["coverage"]) <= 0.03
    md = ["# D-13 — near-twin rule, decided on fresh set C (SYNTHETIC)\n",
          "Rule: when a label names a customer only by surname + initial (e.g. `VIR GHERBI S`) and two candidate customers "
          "share that surname and initial, the line goes to review even if the model is confident.\n",
          "Pre-stated adoption criterion (written before running): adopt if, on set C lines without a reference, confident "
          "errors go down and confident coverage drops by at most 3 points.\n",
          "| Set | Model | Scope | Lines | Confident coverage | Customer errors (confident) | Error 95% upper bound | Ambiguous kept out of confident |",
          "|---|---|---|---|---|---|---|---|", *rows,
          f"\n**Decision on set C: {'ADOPT' if adopt else 'DO NOT ADOPT'}** "
          f"(errors {c0['cust_errors']} → {c1['cust_errors']}, coverage {pct(c0['coverage'])} → {pct(c1['coverage'])}).",
          "\nSet B rows are shown for transparency only: B was used to find the problem, so its 'with rule' numbers are "
          "not a held-out result."]
    for k in ("test_C:False", "test_C:True"):
        errs = out[k]["errors"]
        md.append(f"\nSet C confident errors, {'with' if k.endswith('True') else 'without'} rule ({len(errs)}):")
        md += [f"- `{e['label']}` → {e['got']}, truth {e['truth']} ({e['kind']}, {e['family']})" for e in errs]
    (ROOT / "eval" / "near_twin_C.md").write_text("\n".join(md) + "\n", encoding="utf-8")
    print("\n".join(md))
    return adopt


if __name__ == "__main__":
    main()
