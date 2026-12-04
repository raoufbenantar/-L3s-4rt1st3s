"""Candidate blocking and pairwise features for "which customer paid?" (L4 entity resolution)."""
from __future__ import annotations

import math
from dataclasses import dataclass

from rapidfuzz import fuzz, process
from rapidfuzz.distance import JaroWinkler

from matchpay.organize import normalize as nz
from matchpay.schema import DimCustomer, FactBankLine, FactInvoice

from .combos import subset_sums

FEATURES = [
    "tsr", "partial", "jw_sorted", "skel_tsr", "name_cov", "label_cov", "exact_key", "prefix_hit",
    "initial_hit", "arabic_label", "alias_best", "gap_tsr", "is_top_tsr", "amt_single", "amt_combo",
    "amt_partial", "amt_none", "log_open",
]


@dataclass
class NameForm:
    text: str
    tokens: tuple[str, ...]
    clean: str
    skel: str
    skel_tokens: tuple[str, ...]
    key: str
    is_alias: bool


class CustomerIndex:
    def __init__(self, customers: list[DimCustomer], invoices: list[FactInvoice]):
        self.customers = {c.customer_key: c for c in customers}
        self.forms: dict[str, list[NameForm]] = {}
        self._choices: list[str] = []
        self._choice_owner: list[str] = []
        self._skel_choices: list[str] = []
        for c in customers:
            forms = []
            for text, alias in [(c.name, False)] + [(a, True) for a in c.aliases]:
                toks = nz.tokens(text)
                if not toks:
                    continue
                f = NameForm(text, toks, " ".join(toks), nz.skeleton(text),
                             tuple(nz.skeleton_token(t) for t in toks), nz.name_key(text), alias)
                forms.append(f)
                self._choices.append(f.clean)
                self._skel_choices.append(f.skel)
                self._choice_owner.append(c.customer_key)
            self.forms[c.customer_key] = forms
        self.open_by_customer: dict[str, list[FactInvoice]] = {}
        self.set_invoices(invoices)

    def set_invoices(self, invoices: list[FactInvoice]) -> None:
        self.open_by_customer = {}
        for i in invoices:
            if i.residual > 0:
                self.open_by_customer.setdefault(i.customer_key, []).append(i)

    def candidates(self, label_clean: str, label_skel: str, k: int = 12) -> list[str]:
        if not label_clean:
            return []
        found: dict[str, float] = {}
        for _, score, idx in process.extract(label_clean, self._choices, scorer=fuzz.token_set_ratio, limit=k * 2):
            ck = self._choice_owner[idx]
            found[ck] = max(found.get(ck, 0), score)
        if label_skel:
            for _, score, idx in process.extract(label_skel, self._skel_choices, scorer=fuzz.token_set_ratio, limit=k * 2):
                ck = self._choice_owner[idx]
                found[ck] = max(found.get(ck, 0), score)
        ranked = sorted(found.items(), key=lambda kv: -kv[1])
        return [ck for ck, s in ranked[:k] if s >= 40]


def _token_hits(label_toks: tuple[str, ...], label_skels: tuple[str, ...], form: NameForm) -> tuple[float, float, int, int]:
    """Share of name tokens found in label, share of label tokens found in name, prefix hits, initial hits."""
    name_hit = 0
    prefix = 0
    used_label = set()
    for nt, ns in zip(form.tokens, form.skel_tokens):
        hit = False
        for j, (lt, ls) in enumerate(zip(label_toks, label_skels)):
            if lt == nt or (ls and ls == ns and len(ns) >= 2):
                hit = True
            elif len(lt) >= 3 and (nt.startswith(lt) or lt.startswith(nt)):
                hit = True
                prefix += 1
            if hit:
                used_label.add(j)
                break
        name_hit += hit
    initials = 0
    for j, lt in enumerate(label_toks):
        if len(lt) <= 2 and j not in used_label and any(nt.startswith(lt) for nt in form.tokens):
            initials += 1
            used_label.add(j)
    name_cov = name_hit / max(1, len(form.tokens))
    label_cov = len(used_label) / max(1, len(label_toks))
    return name_cov, label_cov, prefix, initials


def amount_fit(amount: int, invoices: list[FactInvoice]) -> tuple[int, int, int]:
    if amount <= 0 or not invoices:
        return 0, 0, 0
    single = int(any(i.residual == amount for i in invoices))
    combo = 0 if single else int(bool(subset_sums(invoices, amount, max_invoices=6, limit=1, max_nodes=20_000)))
    partial = int(not single and not combo and any(i.residual > amount for i in invoices))
    return single, combo, partial


def pair_features(line: FactBankLine, ck: str, index: CustomerIndex) -> tuple[list[float], dict]:
    label_toks = nz.tokens(line.label_raw)
    label_clean = " ".join(label_toks)
    label_skels = tuple(nz.skeleton_token(t) for t in label_toks)
    label_skel = " ".join(s for s in label_skels if s)
    label_key = " ".join(sorted(label_toks))
    best = None
    for f in index.forms.get(ck, []):
        tsr = fuzz.token_set_ratio(label_clean, f.clean) / 100
        skel_tsr = fuzz.token_set_ratio(label_skel, f.skel) / 100 if label_skel and f.skel else 0.0
        part = fuzz.partial_ratio(label_clean, f.clean) / 100
        jw = JaroWinkler.similarity(label_key, f.key)
        name_cov, label_cov, prefix, initials = _token_hits(label_toks, label_skels, f)
        exact = int(set(f.tokens) <= set(label_toks))
        score = tsr + skel_tsr + name_cov
        cand = dict(tsr=tsr, partial=part, jw_sorted=jw, skel_tsr=skel_tsr, name_cov=name_cov, label_cov=label_cov,
                    exact_key=exact, prefix_hit=min(prefix, 2), initial_hit=min(initials, 2),
                    alias_best=int(f.is_alias), _score=score, _form=f.text)
        if best is None or score > best["_score"]:
            best = cand
    if best is None:
        best = dict(tsr=0, partial=0, jw_sorted=0, skel_tsr=0, name_cov=0, label_cov=0, exact_key=0, prefix_hit=0,
                    initial_hit=0, alias_best=0, _score=0, _form="")
    invs = index.open_by_customer.get(ck, [])
    invs = [i for i in invs if i.date <= line.date]
    s, c, p = amount_fit(line.amount, invs)
    best.update(arabic_label=int(nz.has_arabic(line.label_raw)), amt_single=s, amt_combo=c, amt_partial=p,
                amt_none=int(not (s or c or p)), log_open=math.log1p(len(invs)))
    return best, {"matched_form": best["_form"]}


def line_feature_rows(line: FactBankLine, index: CustomerIndex, k: int = 12) -> list[tuple[str, list[float], dict]]:
    """Feature vectors for every candidate customer of one line (list-level features filled in)."""
    label_toks = nz.tokens(line.label_raw)
    label_clean = " ".join(label_toks)
    label_skel = " ".join(s for s in (nz.skeleton_token(t) for t in label_toks) if s)
    cands = index.candidates(label_clean, label_skel, k=k)
    rows = []
    for ck in cands:
        feats, meta = pair_features(line, ck, index)
        rows.append([ck, feats, meta])
    if rows:
        tsrs = sorted((r[1]["tsr"] + r[1]["skel_tsr"] for r in rows), reverse=True)
        for r in rows:
            own = r[1]["tsr"] + r[1]["skel_tsr"]
            other = tsrs[1] if own == tsrs[0] and len(tsrs) > 1 else tsrs[0]
            r[1]["gap_tsr"] = own - other
            r[1]["is_top_tsr"] = int(own == tsrs[0])
    out = []
    for ck, f, meta in rows:
        vec = [float(f[name]) for name in FEATURES]
        meta = dict(meta, **{k2: f[k2] for k2 in FEATURES})
        out.append((ck, vec, meta))
    return out
