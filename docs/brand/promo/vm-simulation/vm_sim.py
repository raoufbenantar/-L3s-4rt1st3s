#!/usr/bin/env python3
"""Simulated company machine ("vm-compta-01") for the MatchPay connection concept video.

Everything here is SYNTHETIC and local (127.0.0.1). It builds a small wholesaler's server:

  srv/Banque/   bank statement export      (from data/demo)
  srv/Compta/   customer list              (from data/demo)
  srv/ERP/      open invoices export       (from data/demo)
  srv/Caisse/   journal.sqlite             (cash-desk / back-office journal, grows live)
  srv/Logs/     odoo-server.log            (ERP server log, grows live)

and runs three services:

  :8069  mock Odoo port: logs every TCP connection (MatchPay's gate only connects, sends nothing)
         and answers JSON-RPC `common.version`
  :8090  /term   terminal view of the machine's activity (Server-Sent Events)
         /stage  split screen: terminal on the left, MatchPay on the right

Usage: python3 vm_sim.py --root /tmp/vm --repo /path/to/matchpay --matchpay http://127.0.0.1:8016
"""
from __future__ import annotations

import argparse
import json
import queue
import random
import shutil
import socket
import socketserver
import sqlite3
import threading
import time
from datetime import datetime, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
EVENTS: "queue.Queue[dict]" = queue.Queue()
SUBSCRIBERS: list["queue.Queue[dict]"] = []
LOCK = threading.Lock()
RNG = random.Random(26)


def emit(kind: str, text: str) -> None:
    """Publish one terminal line to every connected viewer."""
    ev = {"t": datetime.now().strftime("%H:%M:%S"), "kind": kind, "text": text}
    with LOCK:
        for q in SUBSCRIBERS:
            q.put(ev)


# --------------------------------------------------------------------------- the machine's files
JOURNAL_COLS = "horodatage TEXT, utilisateur TEXT, operation TEXT, document TEXT, montant TEXT, clicks INTEGER, duration_ms INTEGER"
WORKFLOWS = {
    "comptable": [("copier reference facture", 3), ("coller dans le paiement odoo", 4), ("enregistrer paiement", 3)],
    "tresorier": [("export releve bancaire", 2), ("recherchev client par montant", 14), ("saisie paiement client", 6)],
}


def journal_rows(day: datetime, n: int, actor: str) -> list[tuple]:
    rows, minute = [], 0
    inv = f"FA 2026-{RNG.randint(1, 650):04d}"
    for op, clicks in WORKFLOWS[actor]:
        ts = day + timedelta(minutes=minute)
        doc = inv if actor == "comptable" else ""
        amount = f"{RNG.randint(80, 2400) * 500:,}".replace(",", " ") + ",00" if "paiement" in op else ""
        rows.append((ts.strftime("%Y-%m-%dT%H:%M:%S"), actor, op, doc, amount, clicks, 40_000))
        minute += 2 if actor == "comptable" else 4
    return rows


def build(root: Path, repo: Path) -> None:
    srv = root / "srv"
    if root.exists():
        shutil.rmtree(root)
    for d in ("Banque", "Compta", "ERP", "Caisse", "Logs"):
        (srv / d).mkdir(parents=True)
    demo = repo / "data" / "demo"
    shutil.copy(demo / "statement.csv", srv / "Banque" / "releve_decembre_2026.csv")
    shutil.copy(demo / "customers.csv", srv / "Compta" / "clients.csv")
    shutil.copy(demo / "invoices.csv", srv / "ERP" / "factures_ouvertes.csv")
    db = sqlite3.connect(srv / "Caisse" / "journal.sqlite")
    db.execute(f"CREATE TABLE journal ({JOURNAL_COLS})")
    now = datetime.now().replace(second=0, microsecond=0)
    for d in range(40):  # 40 historic runs of each workflow over the last 28 days
        day = (now - timedelta(days=28 - (d % 28))).replace(hour=9 + (d // 28) * 2, minute=0)
        for actor in WORKFLOWS:
            start = day if actor == "comptable" else day.replace(hour=day.hour + 5)
            db.executemany("INSERT INTO journal VALUES (?,?,?,?,?,?,?)", journal_rows(start, d, actor))
    db.commit()
    db.close()
    with open(srv / "Logs" / "odoo-server.log", "w", encoding="utf-8") as f:
        for k in range(12):
            ts = (now - timedelta(minutes=60 - k * 5)).strftime("%Y-%m-%d %H:%M:%S,000")
            f.write(f"{ts} 4242 INFO wholesale odoo.addons.account.models: account.payment {9000 + k} posted\n")


# --------------------------------------------------------------------------- live activity
def activity(root: Path, stop: threading.Event) -> None:
    srv = root / "srv"
    db = sqlite3.connect(srv / "Caisse" / "journal.sqlite", check_same_thread=False)
    pid, n = 4242, 0
    while not stop.is_set():
        n += 1
        now = datetime.now()
        line = f"{now:%Y-%m-%d %H:%M:%S},{now.microsecond // 1000:03d} {pid} INFO wholesale odoo.addons.account.models: account.payment {9100 + n} posted"
        if n % 4 == 0:
            line = f"{now:%Y-%m-%d %H:%M:%S},000 {pid} INFO wholesale werkzeug: 10.0.0.{RNG.randint(10, 40)} \"POST /web/dataset/call_kw\" 200 - token=Bearer abc{n}"
        with open(srv / "Logs" / "odoo-server.log", "a", encoding="utf-8") as f:
            f.write(line + "\n")
        emit("log", line.split(" ", 4)[-1][:110])
        if n % 3 == 0:
            actor = "comptable" if n % 2 else "tresorier"
            rows = journal_rows(now, n, actor)
            db.executemany("INSERT INTO journal VALUES (?,?,?,?,?,?,?)", rows)
            db.commit()
            for r in rows:
                emit("db", f"journal ← {r[1]} · {r[2]}{(' · ' + r[3]) if r[3] else ''}")
        stop.wait(1.1)


# --------------------------------------------------------------------------- mock Odoo port
class OdooPort(socketserver.BaseRequestHandler):
    def handle(self) -> None:
        peer = self.client_address[0]
        self.request.settimeout(0.6)
        try:
            data = self.request.recv(65536)
        except (socket.timeout, OSError):
            data = b""
        if not data:
            emit("net", f":8069 connexion TCP depuis {peer} · sonde, aucune donnée échangée")
            return
        emit("net", f":8069 requête JSON-RPC depuis {peer} · lecture seule")
        body = json.dumps({"jsonrpc": "2.0", "id": 1, "result": {"server_version": "17.0 (simulé)"}}).encode()
        self.request.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: " + str(len(body)).encode() + b"\r\nConnection: close\r\n\r\n" + body)


class ReuseTCP(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


# --------------------------------------------------------------------------- terminal + stage
class Web(BaseHTTPRequestHandler):
    matchpay = "http://127.0.0.1:8016"

    def log_message(self, *_: object) -> None:  # quiet
        pass

    def _send(self, body: bytes, ctype: str) -> None:
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:  # noqa: N802
        if self.path.startswith("/events"):
            q: "queue.Queue[dict]" = queue.Queue()
            with LOCK:
                SUBSCRIBERS.append(q)
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.end_headers()
            try:
                while True:
                    try:
                        ev = q.get(timeout=10)
                        self.wfile.write(f"data: {json.dumps(ev, ensure_ascii=False)}\n\n".encode())
                    except queue.Empty:
                        self.wfile.write(b": ping\n\n")
                    self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError):
                pass
            finally:
                with LOCK:
                    SUBSCRIBERS.remove(q)
            return
        if self.path.startswith("/term"):
            return self._send((HERE / "term.html").read_bytes(), "text/html; charset=utf-8")
        if self.path.startswith("/stage"):
            html = (HERE / "stage.html").read_text(encoding="utf-8").replace("{{MATCHPAY}}", self.matchpay)
            return self._send(html.encode(), "text/html; charset=utf-8")
        if self.path.startswith("/fonts/"):
            f = HERE.parent / "operations" / "fonts" / Path(self.path).name
            if f.is_file():
                return self._send(f.read_bytes(), "font/woff2")
        self.send_error(404)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", required=True)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--matchpay", default="http://127.0.0.1:8016")
    ap.add_argument("--web-port", type=int, default=8090)
    a = ap.parse_args()
    root = Path(a.root)
    build(root, Path(a.repo))
    Web.matchpay = a.matchpay
    stop = threading.Event()
    odoo = ReuseTCP(("127.0.0.1", 8069), OdooPort)
    web = ThreadingHTTPServer(("127.0.0.1", a.web_port), Web)
    web.daemon_threads = True
    threading.Thread(target=odoo.serve_forever, daemon=True).start()
    threading.Thread(target=web.serve_forever, daemon=True).start()
    print(f"vm ready: root={root} stage=http://127.0.0.1:{a.web_port}/stage", flush=True)
    time.sleep(1.5)
    for kind, text in [("sys", "vm-compta-01 · Ubuntu 24.04 · machine virtuelle SIMULÉE"), ("sys", "service odoo.service démarré · écoute 127.0.0.1:8069"),
                       ("sys", "partage /srv monté · Banque/ Compta/ ERP/ Caisse/ Logs/"), ("sys", "journal de caisse : journal.sqlite (240 opérations historiques)"),
                       ("sys", "postgresql : écoute 127.0.0.1:5432 (base ERP)")]:
        emit(kind, text)
        time.sleep(0.4)
    threading.Thread(target=activity, args=(root, stop), daemon=True).start()
    try:
        while True:
            time.sleep(1)
    except KeyboardInterrupt:
        stop.set()


if __name__ == "__main__":
    main()
