"""Canonical business model (layer 2, "Organize").

Only the tables Bank Match needs are built (plan §0ter, B6 lean). Amounts are integer
centimes everywhere: no float arithmetic on money.
"""
from __future__ import annotations

from dataclasses import asdict, dataclass, field
from datetime import date
from typing import Literal

LineType = Literal["customer_payment", "fee", "cheque_rejection", "other_debit", "unknown"]
Method = Literal["rule", "algorithm", "model", "human"]
Band = Literal["confident", "review", "unmatched", "not_customer", "event"]


@dataclass
class DimCustomer:
    customer_key: str            # stable id, e.g. "C0214"
    name: str                    # legal name as in the ERP
    aliases: list[str] = field(default_factory=list)   # Latin/Arabic aliases, trade names
    ref: str = ""
    segment: str = ""

    def to_row(self) -> dict:
        d = asdict(self)
        d["aliases"] = "|".join(self.aliases)
        return d


@dataclass
class FactInvoice:
    invoice_no: str
    customer_key: str
    date: date
    due_date: date
    amount: int                  # centimes
    residual: int                # centimes still open
    status: str = "open"


@dataclass
class FactBankLine:
    line_id: str                 # stable hash: file_hash + position (two identical payments both survive)
    date: date
    amount: int                  # signed centimes, credit > 0
    label_raw: str
    bank: str = ""
    reference: str = ""
    cheque_no: str = ""
    source_file: str = ""
    position: int = 0
    label_clean: str = ""
    line_type: LineType = "unknown"
    quality_score: float = 1.0


@dataclass
class Allocation:
    invoice_no: str
    amount: int                  # centimes applied to this invoice


@dataclass
class Candidate:
    customer_key: str
    name: str
    probability: float
    evidence: dict


@dataclass
class FactPaymentMatch:
    line_id: str
    customer_key: str | None
    allocations: list[Allocation]
    method: Method | None
    confidence: float
    band: Band
    reasons: list[str]
    candidates: list[Candidate] = field(default_factory=list)
    status: str = "proposed"     # proposed | approved | rejected | changed
    approved_by: str = ""
    config_version: str = ""
    flags: list[str] = field(default_factory=list)   # partial, grouped, ambiguous_combination, ...

    @property
    def allocated(self) -> int:
        return sum(a.amount for a in self.allocations)

    def to_dict(self) -> dict:
        d = asdict(self)
        d["allocated"] = self.allocated
        return d
