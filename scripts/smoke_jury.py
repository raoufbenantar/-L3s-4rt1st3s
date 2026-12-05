#!/usr/bin/env python3
"""Exercise the packaged binary through the real HTTP workflow; stdlib only."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def call(base: str, method: str, path: str, payload: dict | None = None, raw: bool = False):
    data = None if payload is None else json.dumps(payload).encode()
    if method == "POST" and data is None:
        data = b""
    request = Request(base + path, data=data, method=method)
    if data is not None and payload is not None:
        request.add_header("Content-Type", "application/json")
    try:
        with urlopen(request, timeout=30) as response:
            body = response.read()
            if response.status != 200:
                raise AssertionError(f"{method} {path}: HTTP {response.status}: {body[:500]!r}")
    except HTTPError as error:
        raise AssertionError(f"{method} {path}: HTTP {error.code}: {error.read()[:1000]!r}") from error
    if raw:
        return body
    return json.loads(body)


def wait_ready(process: subprocess.Popen, base: str) -> None:
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise AssertionError(f"Server exited early with status {process.returncode}")
        try:
            health = call(base, "GET", "/api/health")
            assert health["model"] is True and health["external_calls"] is False
            return
        except (URLError, ConnectionError, TimeoutError, json.JSONDecodeError):
            time.sleep(0.1)
    raise AssertionError("Server did not become ready within 20 seconds")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT, help="Extracted matchpay-jury directory")
    parser.add_argument("--report", type=Path, help="Optional JSON report destination")
    args = parser.parse_args()
    root = args.root.resolve()
    assert (root / "bin/matchpay").is_file(), f"Missing binary under {root}"
    assert (root / "web/build/200.html").is_file(), f"Missing web assets under {root}"

    port = free_port()
    base = f"http://127.0.0.1:{port}"
    checks: list[str] = []
    with tempfile.TemporaryDirectory(prefix="matchpay-jury-smoke-") as temporary:
        env = os.environ.copy()
        env.update({
            "MATCHPAY_ROOT": root,
            "MATCHPAY_DB": str(Path(temporary) / "fresh.db"),
            "MATCHPAY_HOST": "127.0.0.1",
            "MATCHPAY_PORT": str(port),
            "RUST_LOG": "matchpay=warn,tower_http=warn",
        })
        log_path = Path(temporary) / "server.log"
        with log_path.open("wb") as log:
            process = subprocess.Popen([str(root / "run.sh")], cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT)
            try:
                wait_ready(process, base)
                checks.append("fresh binary boot, local model, no external calls")

                html = call(base, "GET", "/", raw=True)
                assert b"<html" in html.lower() and b"MatchPay" in html
                assert b"<html" in call(base, "GET", "/review", raw=True).lower()
                checks.append("built SPA and client-side review route served")

                call(base, "POST", "/api/import/demo/demo")
                summary = call(base, "POST", "/api/run", {"user": "jury-smoke"})
                assert summary["payments"] == 400
                assert call(base, "GET", "/api/ledger")["ok"] is True
                proof = call(base, "GET", "/api/demo/proof")
                assert proof["rule_only"]["lines"] == 120
                assert proof["matchpay"]["proposed"] == 392
                assert proof["truth"]["confident"] == {"n": 310, "correct": 309}
                checks.append("400-payment demo, rule/model proof and all money invariants")

                rows = call(base, "GET", "/api/lines?band=review")
                detail = call(base, "GET", "/api/lines/" + rows[0]["line_id"])
                assert detail["candidates"] and detail["source"]["row"] >= 2
                checks.append("review evidence includes candidates and source-row lineage")

                customer_key = detail["candidates"][0]["customer_key"]
                invoice = next(i for i in detail["open_invoices"][customer_key] if i["available"] > 0)
                amount = min(invoice["available"], detail["amount"])
                duplicate = {
                    "action": "change", "user": "jury-smoke", "customer_key": customer_key,
                    "allocations": [
                        {"invoice_no": invoice["invoice_no"], "amount": amount},
                        {"invoice_no": invoice["invoice_no"], "amount": amount},
                    ],
                }
                try:
                    call(base, "POST", "/api/lines/" + detail["line_id"] + "/decision", duplicate)
                except AssertionError as error:
                    assert "HTTP 400" in str(error), str(error)
                else:
                    raise AssertionError("Duplicate invoice correction was accepted")
                unchanged = call(base, "GET", "/api/lines/" + detail["line_id"])
                assert unchanged["status"] == detail["status"]
                assert unchanged["allocations"] == detail["allocations"]
                checks.append("duplicate invoice correction rejected without changing persisted state")

                confident_rows = call(base, "GET", "/api/lines?band=confident")
                expected_allocations = sum(len(row["allocations"]) for row in confident_rows)
                approved = call(base, "POST", "/api/approve-bulk", {"band": "confident", "user": "jury-smoke"})
                assert approved["approved"] == len(confident_rows) == 310
                exported = call(base, "GET", "/api/export/odoo_payments.csv", raw=True)
                assert exported.startswith(b"\xef\xbb\xbf")
                assert len(exported.splitlines()) == expected_allocations + 1
                checks.append(f"human bulk approval gates the ERP export ({expected_allocations} approved allocations)")

                call(base, "POST", "/api/import/demo/vps")
                vps_summary = call(base, "POST", "/api/run", {"user": "jury-smoke"})
                assert vps_summary["payments"] == 8
                assert call(base, "GET", "/api/ledger")["ok"] is True
                proof = call(base, "GET", "/api/demo/proof")
                assert proof["truth"]["exact"] == {"n": 10, "correct": 10}
                vps = call(base, "GET", "/api/vps/proof")
                assert vps["available"] is True and len(vps["channels"]) == 5
                assert vps["meta"]["matched_ok"] == vps["meta"]["matched_total"] == 10
                assert call(base, "GET", "/api/bi/tables")["kpis"]["ledger_ok"] is True
                assert call(base, "GET", "/api/audit")
                checks.append("five-channel VPS replay: 10/10 exact, BI tables and append-only audit")
            finally:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)
                if process.returncode not in (0, -15):
                    print(log_path.read_text(encoding="utf-8", errors="replace"))

    report = {"status": "passed", "checks": checks}
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
