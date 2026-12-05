#!/usr/bin/env python3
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
    "Archives/2025/releve_mai_2025.pdf": "%PDF-1.4\n% SYNTHETIC placeholder for a scanned statement\n%%EOF\n",
    "_logs/app.log": "2026-12-04T18:02:11 portal export cron: exit 0\n2026-12-04T23:59:58 rotation ok\n",
    "_tmp/empty.csv": "",
    "_tmp/~$factures.xlsx": "",          # Excel lock file: corrupt workbook, engine must report, not crash
    "notes_reunion.txt": "Notes: relancer C103 pour la facture 2026-1205 (echue).\nVerifier le virement BOIS ORAN.\n",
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
