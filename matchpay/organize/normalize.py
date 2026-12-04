"""Arabic/Latin name normalization for Algerian bank labels.

Written from general Arabic and French naming conventions (see test_design.yaml
`known_limitation`): it does not read the synthetic generator's variant lists.

Three representations are produced for a name or label:
- `clean`:     upper-case Latin tokens, accents stripped, Arabic transliterated,
               banking noise and legal forms removed, given names canonicalized.
- `tokens`:    list of `clean` tokens (particles BEN/BOU/AIT/OULD/EL joined to the next token).
- `skeleton`:  consonant skeleton per token (vowels dropped, digraphs unified). Arabic script
               does not write short vowels, so a consonant skeleton is the natural bridge
               between محمد and MOHAMED (both -> MHMD).
"""
from __future__ import annotations

import re
import unicodedata
from functools import lru_cache

# --------------------------------------------------------------------------- Arabic
_AR_DIACRITICS = re.compile("[ؐ-ًؚ-ٰٟۖ-ۭـ]")  # tashkeel + tatweel
_AR_ORTHO = str.maketrans({"أ": "ا", "إ": "ا", "آ": "ا", "ٱ": "ا", "ة": "ه", "ى": "ي", "ؤ": "و", "ئ": "ي"})
_AR_TO_LATIN = {
    "ا": "A", "ب": "B", "ت": "T", "ث": "T", "ج": "DJ", "ح": "H", "خ": "KH", "د": "D", "ذ": "D",
    "ر": "R", "ز": "Z", "س": "S", "ش": "CH", "ص": "S", "ض": "D", "ط": "T", "ظ": "D", "ع": "",
    "غ": "GH", "ف": "F", "ق": "K", "ك": "K", "ل": "L", "م": "M", "ن": "N", "ه": "H", "و": "OU",
    "ي": "I", "ء": "", "پ": "P", "ڤ": "V", "گ": "G",
}
_AR_WORDS = {  # whole-word transliterations where letter-by-letter is misleading
    "بن": "BEN", "ابن": "BEN", "بو": "BOU", "ولد": "OULD", "عبد": "ABD", "ايت": "AIT",
    # common given names (standard Algerian French spellings)
    "محمد": "MOHAMED", "احمد": "AHMED", "يوسف": "YOUCEF", "مصطفي": "MUSTAPHA", "علي": "ALI",
    "عمر": "OMAR", "ابراهيم": "BRAHIM", "خالد": "KHALED", "رشيد": "RACHID", "سعيد": "SAID",
    "كريم": "KARIM", "جمال": "DJAMEL", "حسين": "HOCINE", "سليمان": "SLIMANE", "الطاهر": "TAHAR",
    "طاهر": "TAHAR", "فريد": "FARID", "سليم": "SALIM", "حسن": "HASSAN", "عيسي": "AISSA",
}
_AR_NOISE = {
    "شركه", "مؤسسه", "موسسه", "ذات", "المسؤوليه", "المسووليه", "المحدوده", "تحويل", "من", "دفع",
    "لفائده", "حواله", "شيك", "فاتوره", "رقم", "تسديد", "مؤسسات", "ش", "ذ", "م",
}
_ARABIC_CHAR = re.compile("[؀-ۿ]")


def has_arabic(text: str) -> bool:
    return bool(_ARABIC_CHAR.search(text or ""))


def _arabic_word_to_latin(word: str) -> str:
    word = _AR_DIACRITICS.sub("", word).translate(_AR_ORTHO)
    if word in _AR_NOISE:
        return ""
    if word in _AR_WORDS:
        return _AR_WORDS[word]
    prefix = ""
    if word.startswith("ال") and len(word) > 3:   # definite article
        prefix, word = "EL", word[2:]
    out = []
    for i, ch in enumerate(word):
        lat = _AR_TO_LATIN.get(ch, "")
        if ch == "ا" and i > 0:
            lat = "A"
        if ch == "و" and i == 0:
            lat = "W"
        if ch == "ي" and i == 0:
            lat = "Y"
        out.append(lat)
    return prefix + "".join(out)


def transliterate_arabic(text: str) -> str:
    parts = []
    for tok in re.split(r"\s+", text):
        if has_arabic(tok):
            parts.append(_arabic_word_to_latin(tok))
        else:
            parts.append(tok)
    return " ".join(p for p in parts if p)


# --------------------------------------------------------------------------- Latin
NOISE_TOKENS = frozenset("""
VIR VIRT VIREMENT VIREMENTS VRT VRMT RECU RECUE RECUS RECEIVED RCV DE DU D LA LE LES DES L ORD ORDRE
EN FAVEUR FAV REF REFERENCE REMISE REM CHQ CHEQUE CHEQUES CH N NO NUM NR VERSEMENT VERS ESPECES ESP
PAIEMENT PAIEMT PAIE PMT REGLEMENT REGL RGLT FACT FACTURE FACTURES FA FAC FCT SUR PAR POUR ET A AU AUX
SARL EURL SPA SNC SCS ETS ETAB ETABLISSEMENT ETABLISSEMENTS STE SOCIETE ENTREPRISE ENT CIE GROUPE GRP
MR M MME MLLE BQ BANQUE AGENCE AG CPT COMPTE CCP DZD DA COMMERCIAL COMMERCE
""".split())

# Given-name and particle canonicalization ("transliteration table").
# Baselines receive the same table (plan §0bis: if the model's edge disappears, report it).
GIVEN_NAME_CANON = {
    "MOHAMED": ["MOHAMMED", "MOHAMAD", "MOHAMMAD", "MUHAMMAD", "MUHAMMED", "MOHAMMEDE", "MED", "MOHD", "MHD", "MHAMED", "M'HAMED"],
    "ABDELKADER": ["ABDELKADIR", "ABDELQADER", "ABDELKADDER", "AEK", "ABDEL-KADER"],
    "YOUCEF": ["YOUSSEF", "YOUSEF", "YUSUF", "YOUSOUF", "YOUSSOUF"],
    "MUSTAPHA": ["MUSTAFA", "MOSTEFA", "MOSTAFA", "MUSTAPHE"],
    "AHMED": ["AHMAD", "AHMAT", "HMED"],
    "KHALED": ["KHALID", "KALED"],
    "RACHID": ["RASHID", "RACHED"],
    "SAID": ["SAIED", "SAYED", "SAYID"],
    "AISSA": ["AISA", "ISSA"],
    "BRAHIM": ["IBRAHIM", "IBRAHEEM", "BRAHEM"],
    "SLIMANE": ["SLIMAN", "SOULIMANE", "SULEIMAN", "SOLIMAN"],
    "OMAR": ["OMER", "UMAR", "AMAR"],
    "ALI": ["ALY"],
    "KARIM": ["KAREEM", "KERIM"],
    "NOUREDDINE": ["NOUREDINE", "NOUR-EDDINE", "NUREDDINE", "NOURDINE"],
    "DJAMEL": ["JAMEL", "JAMAL", "DJAMAL"],
    "FARID": ["FAREED"],
    "HOCINE": ["HUSSEIN", "HOUCINE", "HOSSEIN"],
    "HASSAN": ["HASSANE", "HASAN"],
    "ABDELAZIZ": ["ABDELAZIZE", "ABDULAZIZ"],
    "ABDERRAHMANE": ["ABDERAHMANE", "ABDERRAHMAN", "ABDELRAHMANE", "ABDULRAHMAN"],
    "SALIM": ["SELIM", "SALEM"],
    "TAHAR": ["TAHER", "TAHIR"],
    "BOUALEM": ["BOUALAM"],
    "LAKHDAR": ["LAKHDHAR", "LAKDAR"],
}
_CANON = {v: k for k, vs in GIVEN_NAME_CANON.items() for v in vs}
PARTICLES = frozenset({"BEN", "BOU", "AIT", "OULD", "EL", "AL", "ABD"})


def strip_accents(text: str) -> str:
    return "".join(c for c in unicodedata.normalize("NFKD", text) if not unicodedata.combining(c))


@lru_cache(maxsize=200_000)
def tokens(text: str) -> tuple[str, ...]:
    """Clean, canonical tokens of a name or bank label (numbers removed)."""
    if not text:
        return ()
    t = transliterate_arabic(text)
    t = strip_accents(t).upper()
    t = t.replace("'", "").replace("’", "")
    t = re.sub(r"\b([A-Z])\.\s*", r"\1 ", t)          # "A.KADER" -> "A KADER", "B.ALI" -> "B ALI"
    t = re.sub(r"[^A-Z0-9 ]+", " ", t)
    raw = [w for w in t.split() if w and not w.isdigit() and not re.search(r"\d", w)]
    out: list[str] = []
    i = 0
    while i < len(raw):
        w = raw[i]
        nxt = raw[i + 1] if i + 1 < len(raw) else None
        if w in ("A", "AE") and nxt == "KADER":                     # A.KADER -> ABDELKADER
            out.append("ABDELKADER"); i += 2; continue
        if w in NOISE_TOKENS:
            i += 1
            continue
        w = _CANON.get(w, w)
        if w == "AL":
            w = "EL"
        if w == "B" and nxt and nxt not in NOISE_TOKENS:            # B ALI -> BENALI
            w = "BEN"
        if w == "ABDEL" and nxt:                                    # ABDEL KADER -> ABDELKADER
            out.append(_CANON.get("ABDEL" + nxt, "ABDEL" + nxt)); i += 2; continue
        if w in PARTICLES and nxt and nxt not in NOISE_TOKENS:      # BEN ALI -> BENALI, EL HADJ -> ELHADJ
            joined = w + _CANON.get(nxt, nxt)
            out.append(_CANON.get(joined, joined)); i += 2; continue
        if len(w) == 1:                                             # stray initials carry little signal
            out.append(w); i += 1; continue
        out.append(w)
        i += 1
    return tuple(out)


def clean(text: str) -> str:
    return " ".join(tokens(text))


_DIGRAPHS = [("DJ", "J"), ("SH", "C"), ("CH", "C"), ("KH", "K"), ("GH", "G"), ("PH", "F"), ("TH", "T"),
             ("OU", "U"), ("Q", "K"), ("X", "KS"), ("W", "U"), ("Z", "S")]


@lru_cache(maxsize=200_000)
def skeleton_token(tok: str) -> str:
    """Consonant skeleton of one token: MOHAMED -> MHMD, ABDELKADER -> BDLKDR."""
    t = tok
    for a, b in _DIGRAPHS:
        t = t.replace(a, b)
    if t.startswith("EL") and len(t) > 4:   # the article carries no identity
        t = t[2:]
    t = re.sub(r"[AEIOUY]", "", t)
    t = re.sub(r"(.)\1+", r"\1", t)          # collapse doubles: MHMMD -> MHMD
    return t


def skeleton(text: str) -> str:
    return " ".join(s for s in (skeleton_token(t) for t in tokens(text)) if s)


def name_key(text: str) -> str:
    """Order-free key for exact comparison: sorted canonical tokens."""
    return " ".join(sorted(tokens(text)))


INVOICE_REF = re.compile(r"\b(?:FA|FACT|FACTURE|FAC|FCT|INV)?[\s\-/:N°O.]*((?:20\d{2})[\-/ ]?\d{3,5})\b", re.I)


def extract_invoice_refs(label: str) -> list[str]:
    """Candidate invoice numbers in a label, normalized to 'YYYY-NNNN'."""
    refs = []
    for m in INVOICE_REF.finditer(label or ""):
        digits = re.sub(r"\D", "", m.group(1))
        year, num = digits[:4], digits[4:]
        refs.append(f"{year}-{int(num):04d}")
    return refs


CHEQUE_NO = re.compile(r"\b(?:CHQ|CHEQUE|CH)\s*(?:N[°O]?\.?\s*)?(\d{6,8})\b", re.I)


def extract_cheque_no(label: str) -> str:
    m = CHEQUE_NO.search(label or "")
    return m.group(1) if m else ""
