#!/usr/bin/env python3
"""Builds the SYNTHETIC messy dataset for the VPS live test (data collection pillar).

Everything produced here is SYNTHETIC (Kodikos rule: no real data ever). The script
stages files locally under eval/vps/build/, one subfolder per transport channel, so
live_test.sh can push each channel with a DIFFERENT protocol/method (scp, rsync,
sftp, ssh-piped Python, on-VPS curl). The whole point: the collector receives files
that arrived through five independent paths, in a deliberately messy remote folder,
and must still classify, propose and ingest exactly the right ones.

Ground truth (truth.json) records which bank line belongs to which customer/invoice.
The live test compares the engine's proposals against it, row by row, as proof.

Run with the project venv (openpyxl needed for the Excel channel):
    .venv/bin/python eval/vps/build_dataset.py
"""
from __future__ import annotations

import csv
import hashlib
import io
import json
import sys
from pathlib import Path

BUILD = Path(__file__).resolve().parent / "build"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write(path: Path, data: bytes | str) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data.encode("utf-8") if isinstance(data, str) else data)
    return path


# --------------------------------------------------------------------------- truth
# Bank lines of the December statement, in file order (row = position + 2).
TRUTH = [
    {"row": 2,  "date": "2026-12-01", "amount": 150000.00, "customer": "C101", "invoices": [["2026-1201", 150000.00]]},
    {"row": 3,  "date": "2026-12-02", "amount": 30000.00,  "customer": "C101", "invoices": [["2026-1202", 30000.00]]},
    {"row": 4,  "date": "2026-12-02", "amount": 45500.00,  "customer": "C102", "invoices": [["2026-1203", 45500.00]]},
    {"row": 5,  "date": "2026-12-03", "amount": 120000.00, "customer": "C103", "invoices": [["2026-1205", 120000.00]]},
    {"row": 6,  "date": "2026-12-03", "amount": 54000.00,  "customer": "C105", "invoices": [["2026-1208", 54000.00]]},
    {"row": 7,  "date": "2026-12-04", "amount": 33500.00,  "customer": "C106", "invoices": [["2026-1209", 33500.00]]},
    {"row": 8,  "date": "2026-12-04", "amount": -450.00,   "customer": None,   "invoices": None},          # bank fee
    {"row": 9,  "date": "2026-12-05", "amount": 71500.00,  "customer": "C104", "invoices": [["2026-1207", 71500.00]]},
    {"row": 10, "date": "2026-12-05", "amount": 23000.00,  "customer": "C102", "invoices": [["2026-1204", 23000.00]]},
    {"row": 11, "date": "2026-12-05", "amount": -95000.00, "customer": None,   "invoices": None},          # salary, outgoing
]


def build_statement() -> bytes:
    """Bank statement, semicolon_fr profile: cp1256 (Arabic-capable), ';', dd/mm/yyyy."""
    rows = [
        # date, libellé, débit, crédit, date valeur
        ("01/12/2026", "VIR ATLAS BETON REGLEMENT FCT 2026-1201", "", "150 000,00", "02/12/2026"),
        ("02/12/2026", "VIR MEDINA PLATRE ACOMPTE FACTURE 2026-1202", "", "30 000,00", "03/12/2026"),
        ("02/12/2026", "VIREMENT مدينة جبس FACT 2026-1203", "", "45 500,00", "03/12/2026"),
        ("03/12/2026", "CHQ N 5129031 HYDRO SUD SPA", "", "120 000,00", "04/12/2026"),
        ("03/12/2026", "VIR FER EST MATERIEL", "", "54 000,00", "04/12/2026"),
        ("04/12/2026", "VIR ANSA TRADING FACT 2026-1209", "", "33 500,00", "05/12/2026"),
        ("04/12/2026", "FRAIS TENUE DE COMPTE NOVEMBRE", "450,00", "", "04/12/2026"),
        ("05/12/2026", "VIR BOIS ORAN", "", "71 500,00", "06/12/2026"),
        ("05/12/2026", "VIR MEDINA PLATRE", "", "23 000,00", "06/12/2026"),
        ("05/12/2026", "VIREMENT DE SALAIRE NOVEMBRE", "95 000,00", "", "05/12/2026"),
    ]
    buf = io.StringIO()
    w = csv.writer(buf, delimiter=";", lineterminator="\r\n")
    w.writerow(["Date opération", "Libellé", "Débit", "Crédit", "Date valeur"])
    w.writerows(rows)
    return buf.getvalue().encode("cp1256")  # NOT utf-8: the collector must decode Arabic properly


def build_invoices() -> str:
    """Invoice export, utf-8, messy but valid: mixed amount styles, padded keys.

    (No BOM: the loaders try 'utf-8' before 'utf-8-sig', so a BOM breaks the header
    match — one of the robustness findings this live test produced, see PROOF.md.)
    """
    rows = [
        # invoice_no, customer_key, date, due_date, amount, residual, contact
        ("2026-1201", " C101", "2026-11-02", "2026-12-15", "150000.00", "150000.00", "commercial@atlasbeton.dz"),
        ("2026-1202", "C101 ", "2026-11-18", "2026-12-30", "82000,00", "30 000,00", ""),
        ("2026-1203", "C102", "2026-11-20", "2027-01-10", "45 500,00", "45 500,00", "achats@medina.dz"),
        ("2026-1204", "C102", "2026-11-25", "2027-01-15", "23000.00", "23000.00", "achats@medina.dz"),
        ("2026-1205", "C103", "2026-10-28", "2026-12-05", "120000.00", "120000.00", ""),   # overdue
        ("2026-1206", "C104", "2026-11-30", "2026-12-20", "9800.00", "9800.00", ""),
        ("2026-1207", "C104", "2026-12-01", "2027-01-20", "71 500,00", "71 500,00", ""),
        ("2026-1208", "C105", "2026-11-22", "2026-12-22", "54000.00", "54000.00", ""),
        ("2026-1209", "C106", "2026-11-27", "2026-12-27", "33500.00", "33500.00", "ansa@mail.dz"),
        ("2026-1210", "C106", "2026-12-01", "2027-01-05", "1200.00", "1200.00", ""),
    ]
    buf = io.StringIO()
    w = csv.writer(buf, lineterminator="\n")
    w.writerow(["invoice_no", "customer_key", "date", "due_date", "amount", "residual", "contact"])
    w.writerows(rows)
    return buf.getvalue()


def build_customers_csv() -> str:
    """Customer master (sftp channel): utf-8 BOM, Arabic alias, extra unrelated column."""
    rows = [
        ("C101", " SARL ATLAS BETON", "ATLAS BETON|ATLAS", "Béjaïa"),
        ("C102", "EURL MEDINA PLATRE ", "مدينة جبس|MEDINA PLATRE", "Alger"),
        ("C103", "STE HYDRO SUD SPA", "HYDRO SUD", "Ouargla"),
        ("C104", "SARL BOIS D'ORAN", "BOIS ORAN", "Oran"),
        ("C105", "EURL FER EST", "FER EST", "Annaba"),
        ("C106", "SARL ANSA TRADING", "ANSA TRADING", "Constantine"),
    ]
    buf = io.StringIO()
    w = csv.writer(buf, lineterminator="\n")
    w.writerow(["customer_key", "name", "aliases", "contact"])
    w.writerows(rows)
    return buf.getvalue()


def build_customers_xlsx() -> bytes:
    """'Google Sheets' export (rsync channel): xlsx customers, blank rows included."""
    from openpyxl import Workbook
    wb = Workbook()
    ws = wb.worksheets[0]
    ws.append(["customer_key", "name", "aliases", "ref"])
    for k, n, al in [("C101", "SARL ATLAS BETON", "ATLAS BETON"), ("C102", "EURL MEDINA PLATRE", "مدينة جبس"),
                     ("C103", "STE HYDRO SUD SPA", "HYDRO SUD"), ("C104", "SARL BOIS D'ORAN", "BOIS ORAN"),
                     ("C105", "EURL FER EST", "FER EST"), ("C106", "SARL ANSA TRADING", "ANSA TRADING")]:
        ws.append([k, n, al, f"CLI-{k}"])
    ws.append([None, None, None, None])   # blank row: real exports are dirty like this
    ws.append(["", "", "", ""])
    buf = io.BytesIO()
    wb.save(buf)
    return buf.getvalue()


def build_decoy_statement() -> str:
    """Old November statement from a SECOND bank account (channel 2, generated on the VPS):
    generic_csv profile (utf-8, comma, ISO dates, signed amounts). Ingestible too — the
    admin must consciously pick the right one; proof that proposal != silent ingestion."""
    rows = [
        ("2026-11-02", "ACHAT FOURNITURES DE BUREAU", -12500.00, "OP2026-9001"),
        ("2026-11-05", "VIREMENT DIVERS RECUPERATION", 50000.00, "OP2026-9002"),
        ("2026-11-09", "COMMISSION VIREMENT INTERNATIONAL", -8900.00, "OP2026-9003"),
        ("2026-11-16", "REMISE CHEQUE N 4489021", 76000.00, "OP2026-9004"),
        ("2026-11-24", "AGIOS DU MOIS", -32000.00, "OP2026-9005"),
    ]
    buf = io.StringIO()
    w = csv.writer(buf, lineterminator="\n")
    w.writerow(["date", "label", "amount", "reference"])
    w.writerows(rows)
    return buf.getvalue()


def build_portal_csv() -> str:
    """'Customer portal export' (curl channel): bank-shaped but NO known profile ->
    the engine must say 0.5 'unknown bank format, profile to create', not ingest it."""
    buf = io.StringIO()
    w = csv.writer(buf, delimiter=";", lineterminator="\n")
    w.writerow(["date", "montant", "libelle"])
    w.writerows([
        ("05/12/2026", "-1 250,00", "ABONNEMENT PORTAIL CLIENT"),
        ("05/12/2026", "12 400,00", "PAIEMENT CARTE AFFACTURAGE"),
        ("04/12/2026", "-330,00", "FRAIS GESTION PORTAIL"),
    ])
    return buf.getvalue()


def build_remote_gen() -> str:
    """Pure-stdlib Python, piped over ssh and run ON the VPS (channel 2). Generates the
    decoy statement + decoy junk, and backdates archive mtimes so the folder looks lived-in."""
    return '''#!/usr/bin/env python3
"""VPS-side generator for the live test (channel 2: piped over ssh, no scp/rsync/sftp).
SYNTHETIC data only. Creates decoy/junk files and backdates their mtimes."""
import argparse, os, time
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--base", required=True)
a = p.parse_args()
base = Path(a.base) / "demo"

files = {
    "Banque/releve_novembre_compte002.CSV": """date,label,amount,reference
2026-11-02,ACHAT FOURNITURES DE BUREAU,-12500.00,OP2026-9001
2026-11-05,VIREMENT DIVERS RECUPERATION,50000.00,OP2026-9002
2026-11-09,COMMISSION VIREMENT INTERNATIONAL,-8900.00,OP2026-9003
2026-11-16,REMISE CHEQUE N 4489021,76000.00,OP2026-9004
2026-11-24,AGIOS DU MOIS,-32000.00,OP2026-9005
""",
    "Archives/2025/releve_mai_2025.pdf": "%PDF-1.4\\n% SYNTHETIC placeholder for a scanned statement\\n%%EOF\\n",
    "_logs/app.log": "2026-12-04T18:02:11 portal export cron: exit 0\\n2026-12-04T23:59:58 rotation ok\\n",
    "_tmp/empty.csv": "",
    "_tmp/~$factures.xlsx": "",          # Excel lock file: corrupt workbook, engine must report, not crash
    "notes_reunion.txt": "Notes: relancer C103 pour la facture 2026-1205 (echue).\\nVerifier le virement BOIS ORAN.\\n",
}
for rel, content in files.items():
    f = base / rel
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text(content, encoding="utf-8")

# Backdate the archive: May 2025 PDF and its junk neighbours.
old = time.mktime((2025, 5, 31, 12, 0, 0, 0, 0, -1))
for rel in ("Archives/2025/releve_mai_2025.pdf", "_tmp/empty.csv", "_tmp/~$factures.xlsx"):
    os.utime(base / rel, (old, old))
print("remote channel 2 generated", len(files), "files under", base)
'''


def main() -> None:
    if BUILD.exists():
        import shutil
        shutil.rmtree(BUILD)
    manifest: dict[str, dict] = {}

    def keep(rel: str, data: bytes | str, channel: str) -> Path:
        p = write(BUILD / rel, data)
        manifest[rel] = {"channel": channel, "sha256": sha256(p), "bytes": p.stat().st_size}
        return p

    # Channel 1 — scp
    keep("scp/Banque/releve_decembre_compte001.csv", build_statement(), "scp")
    keep("scp/Compta/factures_ouvertes.csv", build_invoices(), "scp")
    # Channel 3 — rsync
    keep("rsync/Drive/Suivi encaissements (2).xlsx", build_customers_xlsx(), "rsync")
    keep("rsync/Drive/readme_sync.md", "# Sync client v2.1\nExporté depuis le Drive, à trier.\n", "rsync")
    keep("rsync/Drive/.~sync.tmp", "\x00\x01\x02partial write\x00", "rsync")
    # Channel 4 — sftp
    keep("sftp/Banque/releve_decembre_compte001 - copie.csv", build_statement(), "sftp")
    keep("sftp/Compta/clients_master.csv", build_customers_csv(), "sftp")
    # Channel 5 — on-VPS loopback curl (served by a local http server on the VPS)
    keep("portal/portal.csv", build_portal_csv(), "curl")
    # Channel 2 — piped over ssh
    keep("remote_gen.py", build_remote_gen(), "ssh-python")

    keep("truth.json", json.dumps({"description": "SYNTHETIC ground truth, December statement, row = position+2",
                                   "lines": TRUTH}, indent=2), "meta")
    write(BUILD / "manifest.sha256",
          "".join(f"{v['sha256']}  {k}  channel={v['channel']}  bytes={v['bytes']}\n" for k, v in sorted(manifest.items())))

    print(f"staged {len(manifest)} files in {BUILD}")
    for rel, v in sorted(manifest.items()):
        print(f"  {v['channel']:10s} {rel}  ({v['bytes']} B, {v['sha256'][:16]}…)")
    if sys.platform == "win32":
        print("note: run the xlsx channel from a POSIX box or adjust paths")


if __name__ == "__main__":
    main()
