#!/usr/bin/env python3
"""Executable spec of the three rapidfuzz scorers MatchPay uses, written from first principles.
The Rust port (crates/automations/src/fuzzy.rs) implements exactly these functions; this script
checks the spec against rapidfuzz on every (label, customer-name) pair the engine meets."""
import math
import sys


def lcs(a: str, b: str) -> int:
    if not a or not b:
        return 0
    prev = [0] * (len(b) + 1)
    for ca in a:
        cur = [0] * (len(b) + 1)
        for j, cb in enumerate(b, 1):
            cur[j] = prev[j - 1] + 1 if ca == cb else max(prev[j], cur[j - 1])
        prev = cur
    return prev[-1]


def indel(a, b):
    return len(a) + len(b) - 2 * lcs(a, b)


def norm_sim(a, b):
    s = len(a) + len(b)
    return 1.0 if s == 0 else 1.0 - indel(a, b) / s


def norm_distance(dist, lensum):
    return 100.0 if lensum == 0 else 100 - 100 * dist / lensum


def token_set_ratio(s1: str, s2: str) -> float:
    ta, tb = set(s1.split()), set(s2.split())
    if not ta or not tb:
        return 0.0
    inter, ab, ba = ta & tb, ta - tb, tb - ta
    if inter and (not ab or not ba):
        return 100.0
    ab_j, ba_j = " ".join(sorted(ab)), " ".join(sorted(ba))
    sect_len = len(" ".join(inter))
    sect_ab = sect_len + (sect_len != 0) + len(ab_j)
    sect_ba = sect_len + (sect_len != 0) + len(ba_j)
    result = norm_distance(indel(ab_j, ba_j), sect_ab + sect_ba)
    if not sect_len:
        return result
    r_ab = norm_distance((sect_len != 0) + len(ab_j), sect_len + sect_ab)
    r_ba = norm_distance((sect_len != 0) + len(ba_j), sect_len + sect_ba)
    return max(result, r_ab, r_ba)


def _partial_impl(s1, s2):
    l1, l2 = len(s1), len(s2)
    chars = set(s1)
    best = 0.0
    for i in range(1, l1):
        if s2[i - 1] in chars:
            best = max(best, norm_sim(s1, s2[:i]))
    for i in range(l2 - l1):
        if s2[i + l1 - 1] in chars:
            best = max(best, norm_sim(s1, s2[i:i + l1]))
    for i in range(l2 - l1, l2):
        if s2[i] in chars:
            best = max(best, norm_sim(s1, s2[i:]))
    return best


def partial_ratio(s1: str, s2: str) -> float:
    if not s1 and not s2:
        return 100.0
    if not s1 or not s2:
        return 0.0
    if len(s1) > len(s2):
        s1, s2 = s2, s1
    best = _partial_impl(s1, s2)
    if best != 1.0 and len(s1) == len(s2):
        best = max(best, _partial_impl(s2, s1))
    return best * 100


def jaro_winkler(s1: str, s2: str, pw: float = 0.1) -> float:
    if not s1 and not s2:
        return 1.0
    if not s1 or not s2:
        return 0.0
    l1, l2 = len(s1), len(s2)
    bound = max(l1, l2) // 2 - 1
    bound = max(bound, 0)
    m1, m2 = [False] * l1, [False] * l2
    m = 0
    for i, c in enumerate(s1):
        for j in range(max(0, i - bound), min(l2, i + bound + 1)):
            if not m2[j] and s2[j] == c:
                m1[i] = m2[j] = True
                m += 1
                break
    if m == 0:
        sim = 0.0
    else:
        t, k = 0, 0
        for i in range(l1):
            if m1[i]:
                while not m2[k]:
                    k += 1
                if s1[i] != s2[k]:
                    t += 1
                k += 1
        t //= 2
        sim = (m / l1 + m / l2 + (m - t) / m) / 3.0
    if sim > 0.7:
        p = 0
        for a, b in zip(s1[:4], s2[:4]):
            if a != b:
                break
            p += 1
        sim += p * pw * (1.0 - sim)
    return sim


if __name__ == "__main__":
    sys.path.insert(0, ".")
    from rapidfuzz import fuzz
    from rapidfuzz.distance import JaroWinkler
    from eval.common import load_dataset
    from matchpay.extensions.bank_match.features import CustomerIndex
    from matchpay.organize import normalize as nz
    worst = {"tsr": 0.0, "partial": 0.0, "jw": 0.0}
    n = 0
    for name in ("demo", "test_B"):
        ds = load_dataset(name)
        idx = CustomerIndex(ds.customers, ds.invoices)
        forms = [f for fs in idx.forms.values() for f in fs]
        for l in ds.lines[:120]:
            toks = nz.tokens(l.label_raw)
            lc, lk = " ".join(toks), " ".join(sorted(toks))
            ls = " ".join(s for s in (nz.skeleton_token(t) for t in toks) if s)
            for f in forms:
                n += 1
                worst["tsr"] = max(worst["tsr"], abs(token_set_ratio(lc, f.clean) - fuzz.token_set_ratio(lc, f.clean)),
                                   abs(token_set_ratio(ls, f.skel) - fuzz.token_set_ratio(ls, f.skel)))
                worst["partial"] = max(worst["partial"], abs(partial_ratio(lc, f.clean) - fuzz.partial_ratio(lc, f.clean)))
                worst["jw"] = max(worst["jw"], abs(jaro_winkler(lk, f.key) - JaroWinkler.similarity(lk, f.key)))
    print(n, "pairs; worst absolute difference vs rapidfuzz:", worst)
