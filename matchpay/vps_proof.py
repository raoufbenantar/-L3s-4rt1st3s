"""Read-only parser and evidence aggregator for the 5-channel VPS live test (eval/vps/)."""
from __future__ import annotations

import json
import re
from pathlib import Path

CHANNEL_META = {
    "scp": ("SCP", "Transfert chiffré du relevé cp1256 et des factures"),
    "ssh-python": ("Python via SSH", "Exécution distante sans transfert : leurre + fichiers bruit"),
    "rsync": ("Rsync", "Export Excel « Google Sheets » + résidus de synchronisation"),
    "sftp": ("SFTP", "Doublon du relevé + référentiel clients"),
    "curl": ("HTTP loopback curl", "Export portail téléchargé en HTTP sur le VPS"),
}

JURY_HIGHLIGHTS = {
    4: "cp1256 Arabe + n° facture",
    9: "Alias « BOIS ORAN »",
    10: "Multi-facture C102 (reste dû)",
    8: "Routage hors client (frais)",
    11: "Routage hors client (salaire)",
}


def _latest(directory: Path, pattern: str) -> Path | None:
    files = sorted(directory.glob(pattern))
    return files[-1] if files else None


def _parse_manifest(path: Path) -> list[dict]:
    if not path.exists():
        return []
    out = []
    for raw in path.read_text(encoding="utf-8").splitlines():
        m = re.match(r"^([0-9a-f]+)\s+(.+?)\s+channel=(\S+)\s+bytes=(\d+)$", raw.strip())
        if m:
            out.append({"sha256": m.group(1), "rel": m.group(2), "channel": m.group(3), "bytes": int(m.group(4))})
    return out


def _parse_log(path: Path | None) -> tuple[dict, list[dict], dict[str, str]]:
    if not path or not path.exists():
        return {}, [], {}
    text = path.read_text(encoding="utf-8", errors="replace")
    meta: dict = {}
    if m := re.search(r"VPS:\s*(\S+)@([^:\s]+):(\d+)\s+remote base:\s*(\S+)", text):
        meta.update(user=m.group(1), host=m.group(2), port=int(m.group(3)), remote_base=m.group(4))
    if m := re.search(r"connected:\s*(\S+)", text):
        meta["node"] = m.group(1)
    if m := re.search(r"live-test-([0-9-]+)\.log", path.name):
        meta["stamp"] = m.group(1)

    steps: list[dict] = []
    cur: dict | None = None
    local_hashes: dict[str, str] = {}
    in_local_hash = False
    for line in text.splitlines():
        if sm := re.match(r"^==========\s*\[\s*([0-9:]+)\s*\]\s*STEP\s+(\S+)\s+(.*?)\s*==========$", line):
            cur = {"time": sm.group(1), "step": sm.group(2), "title": sm.group(3), "lines": []}
            steps.append(cur)
            in_local_hash = False
            continue
        if "local sha256 of every collected file" in line:
            in_local_hash = True
        elif in_local_hash and (hm := re.match(r"^([0-9a-f]{64})\s+\./(.+)$", line.strip())):
            local_hashes[hm.group(2)] = hm.group(1)
        if cur is not None and line.strip():
            cur["lines"].append(line)
    return meta, steps, local_hashes


def build_vps_proof(root: Path) -> dict:
    vps_dir = root / "eval" / "vps"
    logs_dir = vps_dir / "logs"
    build_dir = vps_dir / "build"
    manifest_rows = _parse_manifest(build_dir / "manifest.sha256")
    log_path = _latest(logs_dir, "live-test-*.log")
    scan_path = _latest(logs_dir, "scan-*.json")
    approve_path = _latest(logs_dir, "approve-*.json")
    run_path = _latest(logs_dir, "run-*.json")
    lines_path = _latest(logs_dir, "lines-*.json")
    audit_path = _latest(logs_dir, "audit-*.json")
    truth_path = build_dir / "truth_remote.json"
    if not truth_path.exists():
        truth_path = build_dir / "truth.json"

    if not manifest_rows and not scan_path:
        return {"available": False}

    log_meta, steps, local_hashes = _parse_log(log_path)
    scan = json.loads(scan_path.read_text(encoding="utf-8")) if scan_path else {}
    approve = json.loads(approve_path.read_text(encoding="utf-8")) if approve_path else {}
    run_summary = json.loads(run_path.read_text(encoding="utf-8")) if run_path else {}
    lines = json.loads(lines_path.read_text(encoding="utf-8")) if lines_path else []
    audit = json.loads(audit_path.read_text(encoding="utf-8")) if audit_path else []
    truth_raw = json.loads(truth_path.read_text(encoding="utf-8")) if truth_path.exists() else {"lines": []}

    # Channels breakdown (exclude meta truth.json)
    by_channel: dict[str, list[dict]] = {k: [] for k in CHANNEL_META}
    for row in manifest_rows:
        ch = row["channel"]
        if ch in by_channel:
            by_channel[ch].append({"name": row["rel"], "bytes": row["bytes"], "sha256": row["sha256"][:16]})
    if not by_channel["ssh-python"] and local_hashes:
        for rel in ("Banque/releve_novembre_compte002.CSV", "Archives/2025/releve_mai_2025.pdf",
                    "_logs/app.log", "_tmp/empty.csv", "_tmp/~$factures.xlsx", "notes_reunion.txt"):
            if rel in local_hashes:
                by_channel["ssh-python"].append({"name": rel, "bytes": 0, "sha256": local_hashes[rel][:16]})

    channels = [
        {"id": cid, "label": label, "description": desc, "files": by_channel.get(cid, [])}
        for cid, (label, desc) in CHANNEL_META.items()
    ]

    # Approved paths from audit 'sources:approve' or approve JSON
    approved_paths: set[str] = set()
    for a in audit:
        if a.get("action") == "sources:approve":
            approved_paths = {str(v) for v in a.get("detail", {}).values()}
            break

    # Annotate scan candidates with SHA-256 and duplicate_of warning (PROOF.md Finding #2)
    hash_owners: dict[str, list[str]] = {}
    enriched_cands = []
    for c in scan.get("candidates", []):
        rel = f"{c['folder']}/{c['name']}" if c.get("folder") not in (None, "", ".") else c["name"]
        full_hash = local_hashes.get(rel, "")
        short_hash = full_hash[:16] if full_hash else ""
        if short_hash:
            hash_owners.setdefault(short_hash, []).append(c["name"])
        enriched_cands.append((c, short_hash))

    scan_candidates = []
    approved_hashes = {
        sh for c, sh in enriched_cands if sh and c.get("path") in approved_paths
    }
    for c, sh in enriched_cands:
        is_approved = c.get("path") in approved_paths
        dups = [n for n in hash_owners.get(sh, []) if n != c["name"]] if sh else []
        if is_approved:
            triage = "approved"
        elif not c.get("ingestible"):
            triage = "rejected"
        elif sh and sh in approved_hashes:
            triage = "duplicate_overridden"
        else:
            triage = "decoy_refused"
        scan_candidates.append({
            **c,
            "sha256": sh,
            "duplicate_of": dups[0] if dups else "",
            "triage_status": triage,
        })

    # Truth verification table
    lines_by_row = {l["row"]: l for l in lines}
    verification_rows = []
    ok_count = 0
    for t in sorted(truth_raw.get("lines", []), key=lambda x: x["row"]):
        l = lines_by_row.get(t["row"])
        if not l:
            verification_rows.append({
                "row": t["row"], "date": t["date"], "amount": t["amount"], "label": "-",
                "customer_key": None, "customer_name": None, "invoices": [],
                "expected_invoices": [i[0] for i in (t["invoices"] or [])],
                "band": None, "method": None, "confidence": None, "verdict": "MISSING", "highlight": "",
            })
            continue
        got_invs = sorted(a["invoice_no"] for a in l.get("allocations", []))
        exp_invs = sorted(i[0] for i in (t["invoices"] or []))
        amt_ok = abs(l["amount"] - t["amount"]) < 0.005
        cust_ok = l.get("customer_key") == t.get("customer")
        inv_ok = got_invs == exp_invs
        verdict = "OK" if (amt_ok and cust_ok and inv_ok) else "MISMATCH"
        if verdict == "OK":
            ok_count += 1
        highlight = JURY_HIGHLIGHTS.get(t["row"], "Règle n° facture" if l.get("method") == "rule" else "Modèle local")
        verification_rows.append({
            "row": t["row"],
            "date": l["date"],
            "amount": l["amount"],
            "label": l["label"],
            "customer_key": l.get("customer_key"),
            "customer_name": l.get("customer_name"),
            "invoices": got_invs,
            "expected_invoices": exp_invs,
            "band": l.get("band"),
            "method": l.get("method"),
            "confidence": l.get("confidence"),
            "verdict": verdict,
            "highlight": highlight,
        })

    ledger_ok = any(
        a.get("action") == "run_match" and a.get("detail", {}).get("ledger_ok") is True
        for a in audit
    )
    meta = {
        "host": log_meta.get("host", "ssh.alpha.openscaler.net"),
        "port": log_meta.get("port", 9200),
        "user": log_meta.get("user", "root"),
        "node": log_meta.get("node", "nasro"),
        "remote_base": log_meta.get("remote_base", "/srv/matchpay-live"),
        "stamp": log_meta.get("stamp", ""),
        "scan_seconds": scan.get("seconds", 0.0),
        "run_seconds": run_summary.get("run_seconds", 0.0),
        "ledger_ok": ledger_ok,
        "matched_ok": ok_count,
        "matched_total": len(verification_rows),
        "files_remote": len(local_hashes) or len(scan_candidates),
        "files_scanned": scan.get("scanned", len(scan_candidates)),
        "ingestible_count": sum(1 for c in scan_candidates if c.get("ingestible")),
        "approved_count": len(approved_paths) or (3 if approve else 0),
        "rejected_count": sum(1 for c in scan_candidates if not c.get("ingestible")),
        "ingested_counts": approve.get("counts", {}),
    }

    return {
        "available": True,
        "meta": meta,
        "channels": channels,
        "scan_candidates": scan_candidates,
        "verification_rows": verification_rows,
        "audit": audit,
        "log_steps": steps,
    }
