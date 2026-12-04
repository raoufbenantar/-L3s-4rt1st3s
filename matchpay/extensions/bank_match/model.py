"""Pairwise customer-identification model: logistic regression + Platt (sigmoid) calibration.

Local only: no external AI, no network (decision F6). The model only proposes; a human approves.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path

import joblib
import numpy as np
from sklearn.calibration import CalibratedClassifierCV
from sklearn.linear_model import LogisticRegression
from sklearn.pipeline import make_pipeline
from sklearn.preprocessing import StandardScaler

from .features import FEATURES

DEFAULT_PATH = Path(__file__).resolve().parents[3] / "models" / "bank_match.joblib"

# Value-aware French wording for the evidence card: binary features get a yes/no sentence,
# continuous ones show their value. Contributions are signed: positive pushes towards "this customer".
BINARY_TEXT = {
    "exact_key": ("tous les mots du nom sont dans le libellé", "le nom complet n'apparaît pas"),
    "arabic_label": ("libellé en écriture arabe", "libellé en écriture latine"),
    "alias_best": ("reconnu via un alias / nom commercial", "reconnu via le nom légal"),
    "is_top_tsr": ("meilleur nom parmi les candidats", "un autre nom ressemble davantage"),
    "amt_single": ("une facture ouverte a exactement ce montant", "aucune facture seule à ce montant"),
    "amt_combo": ("plusieurs factures ouvertes font exactement ce montant", "pas de combinaison exacte"),
    "amt_partial": ("le montant correspond à un paiement partiel", "pas de lecture en paiement partiel"),
    "amt_none": ("le montant ne correspond à aucune facture ouverte", "le montant correspond aux factures ouvertes"),
}
CONT_TEXT = {
    "tsr": "similarité des noms", "partial": "recouvrement partiel du nom", "jw_sorted": "similarité Jaro-Winkler",
    "skel_tsr": "squelette consonantique (arabe/latin)", "name_cov": "part du nom retrouvée dans le libellé",
    "label_cov": "part du libellé expliquée par le nom", "prefix_hit": "mots tronqués reconnus",
    "initial_hit": "initiales reconnues", "gap_tsr": "avance sur le nom suivant", "log_open": "nombre de factures ouvertes",
}
FEATURE_LABELS = {**{k: v[0] for k, v in BINARY_TEXT.items()}, **CONT_TEXT}


def describe(feature: str, value: float) -> str:
    if feature in BINARY_TEXT:
        return BINARY_TEXT[feature][0 if value >= 0.5 else 1]
    if feature in ("prefix_hit", "initial_hit"):
        return f"{CONT_TEXT[feature]} : {int(value)}"
    if feature == "log_open":
        import math
        return f"{CONT_TEXT[feature]} : {round(math.expm1(value))}"
    if feature == "gap_tsr":
        return f"{CONT_TEXT[feature]} : {value:+.2f}"
    return f"{CONT_TEXT[feature]} : {value:.0%}"


def _base() -> object:
    return make_pipeline(StandardScaler(), LogisticRegression(C=1.0, max_iter=2000))


@dataclass
class MatchModel:
    calibrated: object = None
    explainer: object = None          # same LR fitted on all data, used for per-feature contributions
    theta: float = 0.9                # confident band threshold (chosen on set A only)
    margin: float = 0.10              # p1 - p2 must exceed this
    meta: dict = field(default_factory=dict)

    def fit(self, X: np.ndarray, y: np.ndarray) -> "MatchModel":
        self.calibrated = CalibratedClassifierCV(_base(), method="sigmoid", cv=5).fit(X, y)
        self.explainer = _base().fit(X, y)
        return self

    def proba(self, X: np.ndarray) -> np.ndarray:
        if len(X) == 0:
            return np.zeros(0)
        return self.calibrated.predict_proba(np.asarray(X, dtype=float))[:, 1]

    def explain(self, vec: list[float], top: int = 4) -> list[dict]:
        scaler, lr = self.explainer.steps[0][1], self.explainer.steps[1][1]
        z = scaler.transform(np.asarray([vec], dtype=float))[0]
        contrib = z * lr.coef_[0]
        order = np.argsort(-np.abs(contrib))[:top]
        return [{"feature": FEATURES[i], "label": describe(FEATURES[i], float(vec[i])), "value": round(float(vec[i]), 3),
                 "effect": round(float(contrib[i]), 3)} for i in order]

    def save(self, path: Path = DEFAULT_PATH) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        joblib.dump(self, path)

    @staticmethod
    def load(path: Path = DEFAULT_PATH) -> "MatchModel":
        if not path.exists():
            raise FileNotFoundError(f"no trained model at {path}; run `make train`")
        return joblib.load(path)
