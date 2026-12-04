"""Business modular processing (plan §19): L1 modules -> L2 processes (config/processes/*.yaml) -> L3 offers.

The runner executes the company's active processes in order on one shared proposal state, then runs the
platform's own verification module (the MPA-1 money ledger) and returns a trace of every module:
what ran, how long, and what it produced. Adding a business process = a new YAML file reusing modules.
"""
from __future__ import annotations

import time
from dataclasses import dataclass, field
from pathlib import Path

import yaml

from matchpay.extensions.bank_match.ledger import reconcile
from matchpay.extensions.bank_match.pipeline import BankMatch, Identifier
from matchpay.schema import DimCustomer, FactBankLine, FactInvoice, FactPaymentMatch

PROCESS_DIR = Path(__file__).resolve().parent.parent / "config" / "processes"


def load_process(name: str) -> dict:
    p = PROCESS_DIR / f"{name}.yaml"
    if not p.exists():
        raise ValueError(f"unknown process '{name}'")
    proc = yaml.safe_load(p.read_text(encoding="utf-8"))
    unknown = [s for s in proc.get("steps", []) if s not in BankMatch.MODULES]
    if unknown:
        raise ValueError(f"process '{name}' uses unknown modules: {unknown}")
    return proc


def list_processes() -> list[dict]:
    return [load_process(p.stem) for p in sorted(PROCESS_DIR.glob("*.yaml"))]


@dataclass
class RunResult:
    matches: list[FactPaymentMatch]
    trace: list[dict] = field(default_factory=list)
    ledger_ok: bool = True
    violations: list[str] = field(default_factory=list)
    seconds: float = 0.0


def run_processes(lines: list[FactBankLine], customers: list[DimCustomer], invoices: list[FactInvoice],
                  identifier: Identifier, cfg: dict, config_version: str) -> RunResult:
    t0 = time.perf_counter()
    active = cfg.get("processes") or ["bank_match", "bounced_cheque_guard"]
    engine = BankMatch(customers, invoices, identifier, cfg, config_version)
    results: dict[str, FactPaymentMatch] = {}
    trace: list[dict] = []
    done: set[str] = set()
    for name in active:
        proc = load_process(name)
        if proc.get("after") and proc["after"] not in done:
            raise ValueError(f"process '{name}' must run after '{proc['after']}'")
        for step in proc["steps"]:
            s0 = time.perf_counter()
            out = getattr(engine, step)(lines, results)
            trace.append({"process": name, "module": step, "ms": round(1000 * (time.perf_counter() - s0), 1), "out": out})
        done.add(name)
    matches = [results[l.line_id] for l in lines if l.line_id in results]
    # Platform verification module: money invariants on the whole run (organize layer).
    s0 = time.perf_counter()
    led = reconcile(lines, invoices, matches)
    trace.append({"process": "platform", "module": "verify_ledger", "ms": round(1000 * (time.perf_counter() - s0), 1),
                  "out": {"ok": led.ok, "violations": len(led.violations)}})
    return RunResult(matches, trace, led.ok, led.violations, round(time.perf_counter() - t0, 3))
