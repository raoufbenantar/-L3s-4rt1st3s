"""Seeded SYNTHETIC dataset generator (customers, open invoices, bank statement, ground truth).

Follows eval/test_design.yaml (frozen). Every output file is labelled SYNTHETIC.
The generator keeps its own name-variant lists and never imports the normalizer.

    python -m eval.generate --set dev_A --out data/dev_A
    python -m eval.generate --set test_B --out data/test_B
    python -m eval.generate --set demo  --out data/demo  --profile generic_csv
"""
from __future__ import annotations

import argparse
import csv
import random
from dataclasses import dataclass, field
from datetime import date, timedelta
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
DESIGN = yaml.safe_load((ROOT / "eval" / "test_design.yaml").read_text(encoding="utf-8"))

# ----------------------------------------------------------------- name material (generator-owned)
SURNAMES = [  # (latin, arabic)
    ("BENALI", "بن علي"), ("BOUZID", "بوزيد"), ("HADDAD", "حداد"), ("MEZIANE", "مزيان"),
    ("BELKACEM", "بلقاسم"), ("CHERIF", "شريف"), ("SAADI", "سعدي"), ("BOUDIAF", "بوضياف"),
    ("KHELIFI", "خليفي"), ("MANSOURI", "منصوري"), ("BENSALEM", "بن سالم"), ("ZERROUKI", "زروقي"),
    ("TOUATI", "تواتي"), ("HAMIDI", "حميدي"), ("AMRANI", "عمراني"), ("OUALI", "والي"),
    ("BRAHIMI", "براهيمي"), ("DJEBBAR", "جبار"), ("GHERBI", "غربي"), ("KACI", "قاسي"),
    ("LAKHAL", "لكحل"), ("MAHDI", "مهدي"), ("NACERI", "ناصري"), ("RAHMANI", "رحماني"),
    ("SAIDI", "سعيدي"), ("TALEB", "طالب"), ("YAHIAOUI", "يحياوي"), ("ZITOUNI", "زيتوني"),
    ("BOUKHARI", "بوخاري"), ("ELALAMI", "العلمي"), ("ELHACHEMI", "الهاشمي"), ("BENYAHIA", "بن يحيى"),
    ("CHAOUCHE", "شاوش"), ("DERRADJI", "دراجي"), ("FERHAT", "فرحات"), ("GUERFI", "قرفي"),
    ("HAMOUDI", "حمودي"), ("KHERBACHE", "خرباش"), ("MEBARKI", "مباركي"), ("OUAHRANI", "وهراني"),
    ("SLIMANI", "سليماني"), ("TERKI", "تركي"), ("BOUCHAMA", "بوشامة"), ("AIT AHMED", "آيت أحمد"),
    ("OULD ALI", "ولد علي"), ("BELHADJ", "بلحاج"), ("DAHMANI", "دحماني"), ("LAOUAR", "لعوار"),
]
GIVEN = [  # (latin, arabic, spelling variants, abbreviations)
    ("MOHAMED", "محمد", ["MOHAMMED", "MOHAMAD", "MUHAMMAD", "MOHAMMET"], ["MED", "MOHD", "M"]),
    ("AHMED", "أحمد", ["AHMAD"], ["A", "AHM"]),
    ("ABDELKADER", "عبد القادر", ["ABDELKADIR", "ABDELQADER"], ["A.KADER", "AEK", "ABDELK"]),
    ("YOUCEF", "يوسف", ["YOUSSEF", "YOUSEF", "YOUSSOF"], ["Y", "YOUC"]),
    ("MUSTAPHA", "مصطفى", ["MUSTAFA", "MOSTEFA"], ["MUST", "M"]),
    ("ALI", "علي", ["ALY"], ["A"]),
    ("OMAR", "عمر", ["OMER", "UMAR"], ["O"]),
    ("BRAHIM", "إبراهيم", ["IBRAHIM"], ["B", "BRA"]),
    ("KHALED", "خالد", ["KHALID"], ["KH", "K"]),
    ("RACHID", "رشيد", ["RASHID"], ["R", "RACH"]),
    ("SAID", "سعيد", ["SAYED"], ["S"]),
    ("KARIM", "كريم", ["KAREEM"], ["K"]),
    ("DJAMEL", "جمال", ["JAMEL", "JAMAL"], ["DJ", "D"]),
    ("HOCINE", "حسين", ["HOUCINE", "HUSSEIN"], ["H"]),
    ("SLIMANE", "سليمان", ["SLIMAN"], ["SL", "S"]),
    ("FARID", "فريد", ["FAREED"], ["F"]),
    ("SALIM", "سليم", ["SELIM"], ["S"]),
    ("NOUREDDINE", "نور الدين", ["NOUREDINE", "NOURDINE"], ["NOUR", "N"]),
    ("HASSAN", "حسن", ["HASSANE"], ["H"]),
    ("TAHAR", "الطاهر", ["TAHER"], ["T"]),
]
NEAR_TWINS = {"MOHAMED": "MOHAND", "KARIM": "KAMEL", "SAID": "SAAD", "FARID": "FARES", "SALIM": "SALAH", "OMAR": "AMMAR"}
FORMS = ["SARL", "EURL", "ETS", "SPA", "SNC"]
SECTORS = ["MATERIAUX", "DISTRIBUTION", "ALIMENTATION GENERALE", "QUINCAILLERIE", "BATIMENT", "IMPORT EXPORT", "COMMERCE"]
TRADE_NAMES = ["QUINCAILLERIE ESSALAM", "DEPOT EL BARAKA", "ALIMENTATION NOUR", "MAGASIN EL AMANE", "COMPTOIR DU SUD",
               "LES FRERES REUNIS", "DEPOT ENNASR", "SUPERETTE EL FADJR", "BATIMAT PLUS", "EL WIAM DISTRIBUTION",
               "AFAK MATERIAUX", "ESSAADA COMMERCE"]
PHONETIC_SWAPS = [("DJ", "J"), ("CH", "SH"), ("OU", "U"), ("KH", "K"), ("Q", "K"), ("EL ", "AL "), ("Y", "I")]
AR_ORTHO_VARIANTS = [("أ", "ا"), ("إ", "ا"), ("ة", "ه"), ("ى", "ي"), ("آ", "ا")]
AR_DIACRITICS = ["َ", "ُ", "ِ", "ّ"]

LABEL_MAX = 40


@dataclass
class Customer:
    key: str
    surname: str
    surname_ar: str
    given: tuple | None
    form: str
    sector: str
    trade_name: str = ""
    twin_of: str = ""

    @property
    def legal_name(self) -> str:
        core = f"{self.surname} {self.given[0]}" if self.given else f"{self.surname} {self.sector}"
        return f"{self.form} {core}"

    @property
    def arabic_name(self) -> str:
        if self.given:
            return f"{self.surname_ar} {self.given[1]}"
        return self.surname_ar


@dataclass
class Invoice:
    no: str
    customer: str
    date: date
    due: date
    amount: int  # centimes
    residual: int


@dataclass
class Line:
    date: date
    amount: int  # centimes, signed
    label: str
    kind: str
    family: str = ""
    customer: str = ""
    invoices: list[str] = field(default_factory=list)
    allocations: list[int] = field(default_factory=list)
    twin: str = ""
    cheque_no: str = ""


# ----------------------------------------------------------------- variant families
def _typo(rng: random.Random, s: str) -> str:
    letters = [i for i, c in enumerate(s) if c.isalpha()]
    if len(letters) < 5:
        return s
    i = rng.choice(letters[1:-1])
    if rng.random() < 0.5:
        return s[:i] + s[i + 1:]
    return s[:i] + rng.choice("AEIOURNSTL") + s[i + 1:]


def render(rng: random.Random, c: Customer, family: str) -> str:
    """How the bank label shows this customer under one variant family."""
    g = c.given
    sur = c.surname
    given = g[0] if g else ""
    tail = given or c.sector
    if family == "F01_canonical":
        return c.legal_name
    if family == "F02_legal_form_moved":
        return rng.choice([f"{sur} {tail}", f"{sur} {tail} {c.form}"])
    if family == "F03_given_spelling":
        if g and g[2]:
            return f"{c.form} {sur} {rng.choice(g[2])}"
        return f"{sur} {tail}"
    if family == "F04_abbreviation":
        if g and g[3]:
            return f"{sur} {rng.choice(g[3])}"
        return f"{c.form} {sur}"
    if family == "F05_reorder":
        return f"{tail} {sur}"
    if family == "F06_truncation":
        name = f"{c.form} {sur} {tail}"
        return name[: rng.randint(max(8, len(sur) + 3), max(9, len(name) - 2))]
    if family == "F07_arabic":
        return rng.choice(["", "شركة ", "مؤسسة "]) + c.arabic_name
    if family == "F08_ben_particle":
        for p in ("BEN", "BOU", "OULD ", "AIT "):
            if sur.startswith(p):
                rest = sur[len(p):].strip()
                return rng.choice([f"{p.strip()} {rest} {tail}", f"{p.strip()[0]}.{rest} {tail}", f"{p.strip()}{rest} {tail}"])
        return f"{sur} {tail}"
    if family == "F09_typo":
        return _typo(rng, f"{sur} {tail}")
    # ---- B-only families
    if family == "H01_article":
        if sur.startswith("EL"):
            return rng.choice([f"{sur[2:]} {tail}", f"EL {sur[2:]} {tail}", f"AL {sur[2:]} {tail}"])
        return rng.choice([f"EL {sur} {tail}", f"{sur} EL {tail}"])
    if family == "H02_arabic_orthography":
        s = c.arabic_name
        for a, b in AR_ORTHO_VARIANTS:
            if a in s and rng.random() < 0.8:
                s = s.replace(a, b)
        chars = list(s)
        for _ in range(rng.randint(1, 3)):
            pos = rng.randrange(len(chars))
            if "؀" <= chars[pos] <= "ۿ":
                chars.insert(pos + 1, rng.choice(AR_DIACRITICS))
        return "".join(chars)
    if family == "H03_combined":
        ab = rng.choice(g[3]) if g and g[3] else c.form
        name = f"{ab} {sur}"
        return name[: max(len(ab) + 4, len(name) - rng.randint(0, 3))]
    if family == "H04_phonetic":
        s = f"{sur} {tail}"
        swaps = [p for p in PHONETIC_SWAPS if p[0] in s]
        if swaps:
            a, b = rng.choice(swaps)
            return s.replace(a, b, 1)
        return s.replace("I", "Y", 1) if "I" in s else s
    if family == "H05_trade_name":
        return c.trade_name or c.legal_name
    raise ValueError(family)


LATIN_FAMILIES_A = ["F01_canonical", "F02_legal_form_moved", "F03_given_spelling", "F04_abbreviation",
                    "F05_reorder", "F06_truncation", "F08_ben_particle", "F09_typo"]
LATIN_FAMILIES_B_ONLY = ["H01_article", "H03_combined", "H04_phonetic", "H05_trade_name"]


def label_for(rng: random.Random, name: str, ref: str | None = None, cheque: str = "") -> str:
    if cheque:
        return f"REMISE CHQ N {cheque} {name}"[:LABEL_MAX + 12]
    if ref:
        return rng.choice([f"VIR RECU {name} FACT {ref}", f"REGLEMENT FA {ref} {name}", f"VIR {name} REF FA-{ref}",
                           f"VIREMENT FACTURE N {ref}"])
    if any("؀" <= ch <= "ۿ" for ch in name):
        return rng.choice([f"VIR RECU {name}", f"تحويل من {name}", f"VIREMENT {name}"])
    return rng.choice([f"VIR RECU {name}", f"VIREMENT DE {name}", f"VRT ORD {name} REF {rng.randint(10000, 99999)}",
                       f"VERSEMENT {name}", f"VIR {name}"])


# ----------------------------------------------------------------- dataset
def build(set_name: str) -> tuple[list[Customer], list[Invoice], list[Line]]:
    seed = DESIGN["seeds"][set_name]
    rng = random.Random(seed)
    sizes = DESIGN["sizes"]
    n_cust = sizes["customers"]
    is_b = set_name in ("test_B", "test_C")

    # Customers: disjoint by construction (different seed, different key prefix, shuffled name pairs).
    prefix = {"dev_A": "A", "test_B": "B", "demo": "C", "demo2": "D", "test_C": "E"}[set_name]
    combos = [(s, g) for s in SURNAMES for g in GIVEN]
    rng.shuffle(combos)
    customers: list[Customer] = []
    used = set()
    trade_pool = TRADE_NAMES[:]
    rng.shuffle(trade_pool)
    for (s, g) in combos:
        if len(customers) >= n_cust - 2 * DESIGN["hard_negatives"]["near_duplicate_customer_pairs"]:
            break
        if (s[0], g[0]) in used:
            continue
        used.add((s[0], g[0]))
        with_given = rng.random() < 0.75
        c = Customer(key=f"{prefix}{len(customers) + 1:03d}", surname=s[0], surname_ar=s[1],
                     given=g if with_given else None, form=rng.choice(FORMS), sector=rng.choice(SECTORS))
        if trade_pool and rng.random() < 0.15:
            c.trade_name = trade_pool.pop()
        customers.append(c)
    # Near-duplicate twins (ambiguous by design)
    twins = []
    candidates = [c for c in customers if c.given and c.given[0] in NEAR_TWINS]
    rng.shuffle(candidates)
    for c in candidates[: DESIGN["hard_negatives"]["near_duplicate_customer_pairs"]]:
        g = c.given
        tg = NEAR_TWINS[g[0]]
        t = Customer(key=f"{prefix}{len(customers) + len(twins) + 1:03d}", surname=c.surname, surname_ar=c.surname_ar,
                     given=(tg, g[1], [], [g[3][-1]] if g[3] else []), form=rng.choice(FORMS), sector=c.sector, twin_of=c.key)
        twins.append(t)
    customers += twins
    while len(customers) < n_cust:  # top up with surname-only firms
        s = rng.choice(SURNAMES)
        customers.append(Customer(key=f"{prefix}{len(customers) + 1:03d}", surname=s[0], surname_ar=s[1], given=None,
                                  form=rng.choice(FORMS), sector=rng.choice(SECTORS)))
    by_key = {c.key: c for c in customers}

    # Invoices
    invoices: list[Invoice] = []
    start = date(2026, 8, 1)
    for i in range(sizes["open_invoices"]):
        c = customers[i % len(customers)] if i < len(customers) else rng.choice(customers)
        d = start + timedelta(days=rng.randint(0, 110))
        amt = rng.choice([rng.randint(40, 600), rng.randint(600, 5000)]) * 500 * 100
        invoices.append(Invoice(no=f"{2026}-{i + 1:04d}", customer=c.key, date=d, due=d + timedelta(days=rng.choice([30, 45, 60])),
                                amount=amt, residual=amt))
    # Same amounts across customers (amount alone must not identify the customer)
    share = DESIGN["hard_negatives"]["same_amount_across_customers"]
    for inv in rng.sample(invoices, int(len(invoices) * share / 2)):
        other = rng.choice([x for x in invoices if x.customer != inv.customer])
        other.amount = other.residual = inv.amount
    inv_by_cust: dict[str, list[Invoice]] = {}
    for inv in invoices:
        inv_by_cust.setdefault(inv.customer, []).append(inv)

    # Lines, by pre-fixed composition
    n_lines = sizes["statement_lines"]
    comp = DESIGN["composition"]
    kinds = []
    for k, sh in comp.items():
        kinds += [k] * round(sh * n_lines)
    kinds = kinds[:n_lines]
    rng.shuffle(kinds)
    latin_fams = LATIN_FAMILIES_A + (LATIN_FAMILIES_B_ONLY if is_b else [])
    arabic_fams = ["F07_arabic"] + (["H02_arabic_orthography"] if is_b else [])

    def open_invs(ck: str, on: date | None = None) -> list[Invoice]:
        # v2: a payment can only settle invoices issued on or before its date (bug found by ledger invariant I6)
        return [i for i in inv_by_cust.get(ck, []) if i.residual > 0 and (on is None or i.date <= on)]

    lines: list[Line] = []
    stmt_start = date(2026, 11, 1)
    singles = [c for c in customers if not c.twin_of]
    twin_pairs = [(by_key[t.twin_of], t) for t in twins]
    for kind in kinds:
        d = stmt_start + timedelta(days=rng.randint(0, 29))
        for _attempt in range(50):
            if kind == "ambiguous" and twin_pairs:
                a, b = rng.choice(twin_pairs)
                c, twin = rng.choice([(a, b), (b, a)])
            else:
                c = rng.choice(singles if kind != "ambiguous" else customers)
                twin = None
            oi = open_invs(c.key, d)
            if kind == "grouped" and len(oi) < 2:
                continue
            if oi:
                break
        else:
            continue
        line = Line(date=d, amount=0, label="", kind=kind, customer=c.key)
        if kind == "ref_in_label":
            inv = rng.choice(oi)
            fam = rng.choice(latin_fams)
            line.family = fam
            line.label = label_for(rng, render(rng, c, fam), ref=inv.no)
            pay = [inv]
        elif kind in ("latin_variant", "partial", "grouped"):
            fam = rng.choice(latin_fams if kind == "latin_variant" else latin_fams + arabic_fams)
            if fam == "H05_trade_name" and not c.trade_name:
                fam = rng.choice(LATIN_FAMILIES_A)
            line.family = fam
            cheque = str(rng.randint(1000000, 9999999)) if rng.random() < 0.2 else ""
            line.cheque_no = cheque
            line.label = label_for(rng, render(rng, c, fam), cheque=cheque)
            if kind == "grouped":
                pay = rng.sample(oi, min(len(oi), rng.randint(2, 4)))
            else:
                pay = [rng.choice(oi)]
        elif kind == "arabic_script":
            fam = rng.choice(arabic_fams)
            line.family = fam
            line.label = label_for(rng, render(rng, c, fam))
            pay = [rng.choice(oi)]
        elif kind == "ambiguous":
            line.family = "ambiguous_initial"
            g0 = c.given[0][0] if c.given else ""
            line.label = label_for(rng, f"{c.surname} {g0}".strip())
            pay = [rng.choice(oi)]
            if twin is not None:
                line.twin = twin.key
                toi = open_invs(twin.key, d)
                if toi:
                    tv = rng.choice(toi)
                    tv.amount = tv.residual = pay[0].residual  # same amount open at the twin
        else:
            raise ValueError(kind)
        if kind == "partial":
            inv = pay[0]
            amt = max(1000_00, (inv.residual * rng.randint(30, 90) // 100) // 100_000 * 100_000)
            amt = min(amt, inv.residual - 100_00)
            line.amount = amt
            line.invoices, line.allocations = [inv.no], [amt]
            inv.residual -= amt
        else:
            line.amount = sum(i.residual for i in pay)
            line.invoices = [i.no for i in pay]
            line.allocations = [i.residual for i in pay]
            for i in pay:
                i.residual = 0
        lines.append(line)

    # Non-customer lines (line-type rules) and cheque rejections (Bounced Cheque Guard)
    for _ in range(12):
        lines.append(Line(date=stmt_start + timedelta(days=rng.randint(0, 29)), amount=-rng.choice([150, 250, 400, 1200]) * 100,
                          label=rng.choice(["FRAIS TENUE DE COMPTE", "COMMISSION VIREMENT", "AGIOS NOVEMBRE", "FRAIS REMISE CHQ"]),
                          kind="fee"))
    cheque_lines = [l for l in lines if l.cheque_no]
    for l in rng.sample(cheque_lines, min(3, len(cheque_lines))):
        lines.append(Line(date=l.date + timedelta(days=rng.randint(3, 8)), amount=-l.amount,
                          label=f"REJET CHQ N {l.cheque_no} IMPAYE DEFAUT PROVISION", kind="cheque_rejection",
                          customer=l.customer, invoices=l.invoices, cheque_no=l.cheque_no))
    lines.sort(key=lambda l: l.date)

    # Restore residuals: the invoice list is the ERP state BEFORE this statement is applied.
    paid = {}
    for l in lines:
        if l.kind in ("fee", "cheque_rejection"):
            continue
        for no, a in zip(l.invoices, l.allocations):
            paid[no] = paid.get(no, 0) + a
    for inv in invoices:
        inv.residual = inv.residual + paid.get(inv.no, 0)
        inv.amount = max(inv.amount, inv.residual)
    return customers, invoices, lines


# ----------------------------------------------------------------- writers
def _fmt_amount_fr(centimes: int) -> str:
    s = f"{abs(centimes) / 100:,.2f}".replace(",", " ").replace(".", ",")
    return s


def write(set_name: str, out: Path, profile: str) -> None:
    customers, invoices, lines = build(set_name)
    out.mkdir(parents=True, exist_ok=True)
    note = f"SYNTHETIC dataset '{set_name}' (seed {DESIGN['seeds'][set_name]}, test design v{DESIGN['version']}). Not real data."
    (out / "README.txt").write_text(note + "\n", encoding="utf-8")
    with open(out / "customers.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["customer_key", "name", "aliases", "ref"])
        for c in customers:
            aliases = [c.arabic_name] + ([c.trade_name] if c.trade_name else [])
            w.writerow([c.key, c.legal_name, "|".join(aliases), f"CLI-{c.key}"])
    names = {c.key: c.legal_name for c in customers}
    with open(out / "invoices.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["invoice_no", "customer_key", "customer_name", "date", "due_date", "amount", "residual"])
        for i in invoices:
            if i.residual <= 0:
                continue
            w.writerow([i.no, i.customer, names[i.customer], i.date.isoformat(), i.due.isoformat(),
                        f"{i.amount / 100:.2f}", f"{i.residual / 100:.2f}"])
    if profile == "generic_csv":
        with open(out / "statement.csv", "w", newline="", encoding="utf-8") as f:
            w = csv.writer(f)
            w.writerow(["date", "label", "amount", "reference"])
            for n, l in enumerate(lines):
                w.writerow([l.date.isoformat(), l.label, f"{l.amount / 100:.2f}", f"OP{seed_ref(set_name, n)}"])
    elif profile == "semicolon_fr":
        with open(out / "statement.csv", "w", newline="", encoding="cp1256") as f:
            w = csv.writer(f, delimiter=";")
            w.writerow(["Date opération", "Libellé", "Débit", "Crédit", "Date valeur"])
            for l in lines:
                deb = _fmt_amount_fr(l.amount) if l.amount < 0 else ""
                cre = _fmt_amount_fr(l.amount) if l.amount > 0 else ""
                w.writerow([l.date.strftime("%d/%m/%Y"), l.label, deb, cre, (l.date + timedelta(days=1)).strftime("%d/%m/%Y")])
    else:
        raise ValueError(profile)
    with open(out / "truth.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["position", "kind", "family", "customer_key", "invoice_nos", "allocations", "twin", "cheque_no"])
        for n, l in enumerate(lines):
            w.writerow([n, l.kind, l.family, l.customer, "|".join(l.invoices),
                        "|".join(f"{a / 100:.2f}" for a in l.allocations), l.twin, l.cheque_no])
    print(f"{set_name}: {len(customers)} customers, {sum(1 for i in invoices if i.residual > 0)} open invoices, "
          f"{len(lines)} statement lines -> {out} ({profile})")


def seed_ref(set_name: str, n: int) -> str:
    return f"{DESIGN['seeds'][set_name] % 1000:03d}{n:05d}"


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--set", required=True, choices=list(DESIGN["seeds"]))
    ap.add_argument("--out", required=True)
    ap.add_argument("--profile", default="generic_csv", choices=["generic_csv", "semicolon_fr"])
    a = ap.parse_args()
    write(a.set, ROOT / a.out if not Path(a.out).is_absolute() else Path(a.out), a.profile)
