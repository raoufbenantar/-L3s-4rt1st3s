"""Three baselines for "which customer paid?". All get the SAME normalizer and transliteration
table as the model (plan §0bis), and the same reference rule and invoice search in the pipeline.
Thresholds are tuned on set A only.
"""
from __future__ import annotations

from rapidfuzz import fuzz, process

from matchpay.extensions.bank_match.features import CustomerIndex, amount_fit
from matchpay.extensions.bank_match.pipeline import Decision
from matchpay.organize import normalize as nz
from matchpay.schema import Candidate, FactBankLine


def _scores(line: FactBankLine, index: CustomerIndex, limit: int = 15) -> list[tuple[str, float]]:
    label = nz.clean(line.label_raw)
    if not label:
        return []
    best: dict[str, float] = {}
    for _, s, idx in process.extract(label, index._choices, scorer=fuzz.token_set_ratio, limit=limit * 2):
        ck = index._choice_owner[idx]
        best[ck] = max(best.get(ck, 0.0), s / 100)
    return sorted(best.items(), key=lambda kv: -kv[1])[:limit]


class ExactName:
    name, method = "B1_exact_name", "baseline"

    def identify(self, line, index):
        toks = set(nz.tokens(line.label_raw))
        hits = [ck for ck, forms in index.forms.items() if any(f.tokens and set(f.tokens) <= toks for f in forms)]
        cands = [Candidate(ck, index.customers[ck].name, 1.0, {}) for ck in hits[:3]]
        if len(hits) == 1:
            return Decision(hits[0], True, cands, ["exact name contained in label"])
        if len(hits) > 1:
            return Decision(hits[0], False, cands, ["several exact names"])
        return Decision(None, False, [], ["no exact name"])


class FuzzyName:
    method = "baseline"

    def __init__(self, tau: float = 0.9):
        self.tau, self.name = tau, "B2_fuzzy_name"

    def identify(self, line, index):
        sc = _scores(line, index)
        if not sc or sc[0][1] < 0.5:
            return Decision(None, False, [], ["no fuzzy candidate"])
        cands = [Candidate(ck, index.customers[ck].name, s, {}) for ck, s in sc[:3]]
        s2 = sc[1][1] if len(sc) > 1 else 0.0
        return Decision(sc[0][0], sc[0][1] >= self.tau and sc[0][1] > s2, cands, [f"fuzzy {sc[0][1]:.2f}"])


class FuzzyAmount:
    method = "baseline"

    def __init__(self, tau: float = 0.8):
        self.tau, self.name = tau, "B3_fuzzy_amount"

    def identify(self, line, index):
        sc = _scores(line, index)
        if not sc or sc[0][1] < 0.5:
            return Decision(None, False, [], ["no fuzzy candidate"])
        fit = []
        for ck, s in sc:
            if s < self.tau:
                continue
            invs = [i for i in index.open_by_customer.get(ck, []) if i.date <= line.date]
            single, combo, _ = amount_fit(line.amount, invs)
            if single or combo:
                fit.append((ck, s))
        cands = [Candidate(ck, index.customers[ck].name, s, {}) for ck, s in sc[:3]]
        if len(fit) == 1:
            return Decision(fit[0][0], True, cands, [f"fuzzy {fit[0][1]:.2f} + amount fits"])
        return Decision(fit[0][0] if fit else sc[0][0], False, cands, ["no unique fuzzy+amount fit"])
