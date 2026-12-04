"""Export the trained scikit-learn model to plain JSON for the Rust runtime.

    python -m eval.export_model   -> models/bank_match.json

Training stays in Python (offline); inference runs in Rust. The JSON holds, for each of the
5 calibration folds, the scaler (mean, scale), the logistic-regression weights and the Platt
sigmoid (a, b): p = mean_folds( 1 / (1 + exp(a * f + b)) ), f = w . ((x - mean) / scale) + b0.
The explainer (same LR on all data) gives per-feature contributions for the evidence card.
The export is verified against scikit-learn on every candidate pair of set A before it is written.
"""
from __future__ import annotations

import json
import math

import numpy as np

from matchpay.extensions.bank_match.features import FEATURES
from matchpay.extensions.bank_match.model import DEFAULT_PATH, MatchModel

from .common import ROOT
from .train import build_rows
from .common import load_dataset


def _lr(pipe) -> dict:
    sc, lr = pipe.steps[0][1], pipe.steps[1][1]
    return {"mean": sc.mean_.tolist(), "scale": sc.scale_.tolist(), "coef": lr.coef_[0].tolist(),
            "intercept": float(lr.intercept_[0])}


def export() -> dict:
    m = MatchModel.load()
    folds = []
    for cc in m.calibrated.calibrated_classifiers_:
        cal = cc.calibrators[0]
        folds.append({**_lr(cc.estimator), "a": float(cal.a_), "b": float(cal.b_)})
    return {"version": 1, "features": FEATURES, "theta": m.theta, "margin": m.margin, "folds": folds,
            "explainer": _lr(m.explainer), "meta": {k: v for k, v in m.meta.items() if k != "theta_table"}}


def proba(js: dict, x: list[float]) -> float:
    ps = []
    for f in js["folds"]:
        z = sum(w * (v - mu) / s for w, v, mu, s in zip(f["coef"], x, f["mean"], f["scale"])) + f["intercept"]
        ps.append(1.0 / (1.0 + math.exp(f["a"] * z + f["b"])))
    return sum(ps) / len(ps)


def main():
    js = export()
    X, _y, _g, _l, _m = build_rows(load_dataset("dev_A"))
    ref = MatchModel.load().proba(X)
    mine = np.array([proba(js, list(r)) for r in X])
    err = float(np.max(np.abs(ref - mine)))
    assert err < 1e-9, f"export does not reproduce scikit-learn (max abs err {err})"
    out = DEFAULT_PATH.with_suffix(".json")
    out.write_text(json.dumps(js, indent=1))
    print(f"wrote {out.relative_to(ROOT)} — {len(X)} pairs checked, max abs error {err:.2e}")


if __name__ == "__main__":
    main()
