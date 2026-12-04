"""Load a generated dataset directory (customers, invoices, statement, truth)."""
from __future__ import annotations

import csv
from dataclasses import dataclass
from pathlib import Path

from matchpay.collect.csv_loader import load_customers, load_invoices, load_statement
from matchpay.schema import DimCustomer, FactBankLine, FactInvoice

ROOT = Path(__file__).resolve().parent.parent


@dataclass
class Truth:
    kind: str
    family: str
    customer_key: str
    invoices: list[str]
    allocations: list[int]
    twin: str


@dataclass
class Dataset:
    name: str
    customers: list[DimCustomer]
    invoices: list[FactInvoice]
    lines: list[FactBankLine]
    truth: dict[str, Truth]          # by line_id


def load_dataset(name: str) -> Dataset:
    d = ROOT / "data" / name
    if not d.exists():
        raise SystemExit(f"{d} missing: run `make data`")
    stmt = load_statement(d / "statement.csv")
    truth_by_pos = {}
    with open(d / "truth.csv", encoding="utf-8") as f:
        for r in csv.DictReader(f):
            truth_by_pos[int(r["position"])] = Truth(
                r["kind"], r["family"], r["customer_key"], [x for x in r["invoice_nos"].split("|") if x],
                [round(float(x) * 100) for x in r["allocations"].split("|") if x], r["twin"])
    truth = {l.line_id: truth_by_pos[l.position] for l in stmt.lines}
    return Dataset(name, load_customers(d / "customers.csv"), load_invoices(d / "invoices.csv"), stmt.lines, truth)


PAYMENT_KINDS = ("ref_in_label", "latin_variant", "arabic_script", "grouped", "partial", "ambiguous")
