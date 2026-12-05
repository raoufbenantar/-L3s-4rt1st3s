"""MatchPay test suite: normalizer, loader, rules, combinations, pipeline, bounced cheques, API, export.

Run with `make test` (pytest). Uses the generated synthetic datasets in data/.
"""
from __future__ import annotations

import copy
import csv
import io
from datetime import date

import pytest

from matchpay.collect.csv_loader import ValidationError, load_statement, parse_amount
from matchpay.extensions.bank_match.combos import allocate, subset_sums
from matchpay.extensions.bank_match.model import MatchModel
from matchpay.extensions.bank_match.pipeline import BankMatch, ModelIdentifier
from matchpay.extensions.bank_match.rules import classify_line, reference_match
from matchpay.organize import normalize as nz
from matchpay.schema import DimCustomer, FactBankLine, FactInvoice


def inv(no, ck, amount, d=date(2026, 9, 1)):
    return FactInvoice(no, ck, d, d, amount, amount)


def line(label, amount, pos=0, d=date(2026, 11, 5)):
    return FactBankLine(f"L{pos}", d, amount, label, position=pos, label_clean=nz.clean(label))


# ------------------------------------------------------------------ normalizer
@pytest.mark.parametrize("a,b", [
    ("VIR RECU DE ETS BENALI MED", "SARL BEN ALI MOHAMMED"),
    ("B.ALI MOHAMED", "BENALI MOHAMED"),
    ("A.KADER BOUZID", "BOUZID ABDELKADER"),
])
def test_normalizer_name_variants_share_a_key(a, b):
    assert nz.name_key(a) == nz.name_key(b)


def test_arabic_and_latin_share_consonant_skeleton():
    assert set(nz.skeleton("محمد بن علي").split()) == set(nz.skeleton("BENALI MOHAMED").split())


def test_invoice_and_cheque_extraction():
    assert nz.extract_invoice_refs("VIR SARL X REF FA-2026-0412") == ["2026-0412"]
    assert nz.extract_cheque_no("REMISE CHQ N 1234567 B.ALI") == "1234567"
    assert nz.extract_invoice_refs("VRT ORD X REF 52179") == []


# ------------------------------------------------------------------ loader
def test_amounts_are_exact_centimes():
    assert parse_amount("1 245 000,10", ",", " ") == 124500010
    assert parse_amount("0.29") == 29


def test_identical_payments_both_survive_and_get_distinct_ids():
    raw = "date,label,amount,reference\n2026-11-02,VIR X,1000.00,\n2026-11-02,VIR X,1000.00,\n".encode()
    res = load_statement(raw, "generic_csv")
    assert len(res.lines) == 2 and res.lines[0].line_id != res.lines[1].line_id
    assert res.warnings


def test_bad_rows_reject_the_whole_file():
    raw = "date,label,amount,reference\n2026-13-45,VIR X,1000.00,\n".encode()
    with pytest.raises(ValidationError):
        load_statement(raw, "generic_csv")


def test_semicolon_cp1256_profile_is_detected():
    text = "Date opération;Libellé;Débit;Crédit;Date valeur\n02/11/2026;تحويل من محمد;;1 000,00;03/11/2026\n"
    res = load_statement(text.encode("cp1256"))
    assert res.profile == "semicolon_fr" and res.lines[0].amount == 100000 and "محمد" in res.lines[0].label_raw


# ------------------------------------------------------------------ rules and combinations
def test_line_types():
    assert classify_line(line("FRAIS TENUE DE COMPTE", -15000)) == "fee"
    assert classify_line(line("REJET CHQ N 1234567 IMPAYE", -100000)) == "cheque_rejection"
    assert classify_line(line("VIR X", 100000)) == "customer_payment"


def test_reference_rule_full_and_partial():
    invs = {"2026-0001": inv("2026-0001", "C1", 50000)}
    full = reference_match(line("REGLEMENT FA 2026-0001", 50000), invs)
    part = reference_match(line("REGLEMENT FA 2026-0001", 20000), invs)
    assert full.exact and full.customer_key == "C1"
    assert not part.exact and "partial" in part.flags


def test_subset_sum_unique_vs_ambiguous():
    invs = [inv("A", "C", 100), inv("B", "C", 200), inv("D", "C", 300)]
    assert [sorted(i.invoice_no for i in s) for s in subset_sums(invs, 500)] == [["B", "D"]]
    ambiguous = invs + [inv("E", "C", 400)]
    assert not allocate(500, ambiguous).unique          # B+D and A+E both fit -> human review


def test_allocation_never_uses_future_invoices():
    future = inv("F", "C", 1000, d=date(2026, 12, 1))
    assert allocate(1000, [future], pay_date=date(2026, 11, 5)).kind == "none"


# ------------------------------------------------------------------ pipeline
@pytest.fixture(scope="module")
def demo():
    from eval.common import load_dataset
    return load_dataset("demo")


@pytest.fixture(scope="module")
def model():
    return MatchModel.load()


def test_pipeline_proposes_every_line_and_never_overspends_an_invoice(demo, model):
    res = BankMatch(demo.customers, demo.invoices, ModelIdentifier(model)).run([copy.copy(l) for l in demo.lines])
    assert len(res) == len(demo.lines)
    used: dict[str, int] = {}
    for m in res:
        if m.band == "event":
            continue
        for a in m.allocations:
            used[a.invoice_no] = used.get(a.invoice_no, 0) + a.amount
    residual = {i.invoice_no: i.residual for i in demo.invoices}
    assert all(used[k] <= residual[k] for k in used)
    assert all(m.status == "proposed" for m in res)       # nothing is auto-applied in pilot


def test_confident_band_is_precise_on_demo(demo, model):
    res = BankMatch(demo.customers, demo.invoices, ModelIdentifier(model)).run([copy.copy(l) for l in demo.lines])
    conf = [m for m in res if m.band == "confident"]
    wrong = [m for m in conf if m.customer_key != demo.truth[m.line_id].customer_key]
    assert len(conf) > 200 and len(wrong) <= 2


def test_bounced_cheque_links_to_its_deposit(demo, model):
    res = BankMatch(demo.customers, demo.invoices, ModelIdentifier(model)).run([copy.copy(l) for l in demo.lines])
    events = [m for m in res if m.band == "event"]
    assert events and all(any(f.startswith("linked:") for f in m.flags) for m in events)
    assert all(a.amount < 0 for m in events for a in m.allocations)


# ------------------------------------------------------------------ API + export
def test_api_flow_import_run_correct_approve_export():
    from fastapi.testclient import TestClient

    from matchpay.api import app
    c = TestClient(app)
    assert c.get("/api/health").json()["external_calls"] is False
    c.post("/api/import/demo/demo2")
    s = c.post("/api/run", json={"user": "comptable"}).json()
    assert s["payments"] == 400
    review = c.get("/api/lines?band=review").json()[0]
    detail = c.get(f"/api/lines/{review['line_id']}").json()
    ck = detail["candidates"][0]["customer_key"]
    first = next(i for i in detail["open_invoices"][ck] if i["available"] > 0)
    amount = min(first["available"], review["amount"])
    r = c.post(f"/api/lines/{review['line_id']}/decision",
               json={"action": "change", "user": "comptable", "customer_key": ck,
                     "allocations": [{"invoice_no": first["invoice_no"], "amount": amount}]})
    assert r.status_code == 200 and r.json()["status"] == "changed"
    # Duplicate invoice IDs must not bypass I2 by each passing the individual residual check.
    before_duplicate = c.get(f"/api/lines/{review['line_id']}").json()
    duplicate = c.post(f"/api/lines/{review['line_id']}/decision",
                       json={"action": "change", "user": "comptable", "customer_key": ck,
                             "allocations": [{"invoice_no": first["invoice_no"], "amount": amount},
                                             {"invoice_no": first["invoice_no"], "amount": amount}]})
    assert duplicate.status_code == 400
    after_duplicate = c.get(f"/api/lines/{review['line_id']}").json()
    assert after_duplicate["status"] == before_duplicate["status"]
    assert after_duplicate["allocations"] == before_duplicate["allocations"]
    # I6 applies to human corrections too, not only automatic allocation.
    from matchpay.api import W
    future = inv("FUTURE-REJECT", ck, 100, d=date(2099, 1, 1))
    W.invoices.append(future)
    try:
        future_result = c.post(f"/api/lines/{review['line_id']}/decision",
                               json={"action": "change", "user": "comptable", "customer_key": ck,
                                     "allocations": [{"invoice_no": future.invoice_no, "amount": 1}]})
        assert future_result.status_code == 400
    finally:
        W.invoices.remove(future)
    too_much = c.post(f"/api/lines/{review['line_id']}/decision",
                      json={"action": "change", "user": "comptable", "customer_key": ck,
                            "allocations": [{"invoice_no": first["invoice_no"], "amount": first["available"] + 1e9}]})
    assert too_much.status_code == 400
    assert c.post("/api/approve-bulk", json={"band": "confident", "user": "comptable"}).json()["approved"] > 200
    rows = list(csv.DictReader(io.StringIO(c.get("/api/export/odoo_payments.csv").content.decode("utf-8-sig"))))
    assert rows and all(float(r["amount"]) > 0 for r in rows)
    assert any(a["action"] == "decision:change" for a in c.get("/api/audit").json())


# ------------------------------------------------------------------ MPA-1 money ledger
@pytest.mark.parametrize("name", ["dev_A", "test_B", "demo", "demo2"])
def test_money_invariants_hold_on_every_dataset(name, model):
    from eval.common import load_dataset
    from matchpay.extensions.bank_match.ledger import reconcile
    ds = load_dataset(name)
    lines = [copy.copy(l) for l in ds.lines]
    led = reconcile(lines, ds.invoices, BankMatch(ds.customers, ds.invoices, ModelIdentifier(model)).run(lines))
    assert led.ok, led.violations[:5]
    t = led.totals
    assert t["credits"] == t["allocated_committed"] + t["allocated_reserved"] + t["unapplied"]
    assert all(l.allocated + l.unapplied == l.amount for l in led.lines if l.amount > 0)


def test_ledger_commit_reserve_reject_semantics():
    from matchpay.extensions.bank_match.ledger import reconcile
    from matchpay.schema import Allocation, FactPaymentMatch
    invs = [inv("A", "C1", 100_000), inv("B", "C1", 50_000)]
    l1, l2 = line("VIR C1", 100_000, 1), line("VIR C1", 50_000, 2)
    m1 = FactPaymentMatch(l1.line_id, "C1", [Allocation("A", 100_000)], "model", 0.9, "confident", [], status="approved")
    m2 = FactPaymentMatch(l2.line_id, "C1", [Allocation("B", 50_000)], "model", 0.6, "review", [], status="rejected")
    led = reconcile([l1, l2], invs, [m1, m2])
    by = {i.invoice_no: i for i in led.invoices}
    assert led.ok and by["A"].committed == 100_000 and by["A"].residual_after == 0
    assert "B" not in by                                   # rejected allocation holds nothing
    assert led.totals["unapplied"] == 50_000               # the rejected payment stays unapplied


def test_ledger_flags_double_spend_and_future_invoice():
    from matchpay.extensions.bank_match.ledger import reconcile
    from matchpay.schema import Allocation, FactPaymentMatch
    invs = [inv("A", "C1", 100_000), inv("F", "C1", 10_000, d=date(2026, 12, 20))]
    l1, l2 = line("X", 100_000, 1), line("Y", 100_000, 2)
    bad = [FactPaymentMatch(l1.line_id, "C1", [Allocation("A", 100_000)], "model", 1, "review", []),
           FactPaymentMatch(l2.line_id, "C1", [Allocation("A", 90_000), Allocation("F", 10_000)], "model", 1, "review", [])]
    v = " ".join(reconcile([l1, l2], invs, bad).violations)
    assert "I2 A" in v and "I6" in v


def test_reference_rule_ignores_future_invoices():
    invs = {"2026-0009": inv("2026-0009", "C1", 50_000, d=date(2026, 12, 15))}
    assert reference_match(line("REGLEMENT FA 2026-0009", 50_000), invs) is None


def test_near_twin_detector():
    from matchpay.extensions.bank_match.features import CustomerIndex
    custs = [DimCustomer("C1", "SARL GHERBI SAID"), DimCustomer("C2", "EURL GHERBI SALAH"), DimCustomer("C3", "SPA GHERBI KARIM")]
    idx = CustomerIndex(custs, [])
    assert sorted(ModelIdentifier.near_twins(line("VIR GHERBI S", 1000), idx, ["C1", "C2", "C3"])) == ["C1", "C2"]
    assert ModelIdentifier.near_twins(line("VIR GHERBI KARIM", 1000), idx, ["C1", "C2", "C3"]) == []
    assert ModelIdentifier.near_twins(line("REMISE CHQ N 1234567 GHERBI", 1000), idx, ["C1", "C2"]) == []


# ------------------------------------------------------------------ business modular processing + collection engine
def test_runner_executes_processes_module_by_module(demo, model):
    from matchpay.extensions.bank_match.pipeline import load_config
    from matchpay.runner import list_processes, run_processes
    cfg, ver = load_config()
    names = {p["name"] for p in list_processes()}
    assert {"bank_match", "bounced_cheque_guard"} <= names
    lines = [copy.copy(l) for l in demo.lines]
    rr = run_processes(lines, demo.customers, demo.invoices, ModelIdentifier(model), cfg, ver)
    mods = [t["module"] for t in rr.trace]
    assert mods[0] == "classify_line" and mods[-1] == "verify_ledger" and "detect_cheque_events" in mods
    assert rr.ledger_ok and len(rr.matches) == len(demo.lines)
    # same proposals as the monolithic call
    ref = BankMatch(demo.customers, demo.invoices, ModelIdentifier(model)).run([copy.copy(l) for l in demo.lines])
    assert [(m.line_id, m.customer_key, m.band) for m in rr.matches] == [(m.line_id, m.customer_key, m.band) for m in ref]


def test_unknown_module_in_a_process_is_refused(tmp_path, monkeypatch):
    import matchpay.runner as runner
    (tmp_path / "bad.yaml").write_text("name: bad\nsteps: [classify_line, delete_everything]\n")
    monkeypatch.setattr(runner, "PROCESS_DIR", tmp_path)
    with pytest.raises(ValueError):
        runner.load_process("bad")


def test_collection_engine_finds_and_classifies_inbox(tmp_path, monkeypatch):
    from eval import make_inbox
    from matchpay.collect import discovery
    monkeypatch.setattr(make_inbox, "INBOX", tmp_path / "inbox")
    make_inbox.main()
    monkeypatch.setenv("MATCHPAY_SCAN_ROOTS", str(tmp_path / "inbox"))
    r = discovery.discover()
    kinds = {c["name"]: c["kind"] for c in r["candidates"]}
    assert kinds["releve_novembre_2026.csv"] == "bank_statement"
    assert kinds["export_factures_ouvertes.xlsx"] == "invoices"
    assert kinds["clients.csv"] == "customers"
    assert kinds["releve_octobre_2026.pdf"] == "document_pdf"
    assert set(r["proposal"]) == {"bank_statement", "invoices", "customers"}
    # approved Excel invoices load through the normal loader
    from matchpay.collect.csv_loader import load_invoices
    inv = next(c for c in r["candidates"] if c["kind"] == "invoices")
    assert len(load_invoices(discovery.read_approved(inv["path"]))) > 100


def test_collection_engine_refuses_files_outside_allowlist(tmp_path, monkeypatch):
    from matchpay.collect import discovery
    allowed = tmp_path / "allowed"
    allowed.mkdir()
    secret = tmp_path / "secret.csv"
    secret.write_text("a,b\n1,2\n")
    monkeypatch.setenv("MATCHPAY_SCAN_ROOTS", str(allowed))
    with pytest.raises(PermissionError):
        discovery.read_approved(str(secret))


def test_kill_switch_stops_scan_and_reads():
    from fastapi.testclient import TestClient

    from matchpay.api import app
    c = TestClient(app)
    assert c.post("/api/sources/switch", json={"enabled": False, "user": "admin"}).json()["enabled"] is False
    assert c.get("/api/sources/scan").status_code == 423
    assert c.post("/api/sources/switch", json={"enabled": True, "user": "admin"}).json()["enabled"] is True
    assert c.get("/api/sources/scan").status_code == 200
    assert any(a["action"] == "sources:switch" for a in c.get("/api/audit").json())


def test_demo_proof_rule_vs_matchpay_against_synthetic_truth(tmp_path, monkeypatch):
    from fastapi.testclient import TestClient
    from matchpay import api
    c = TestClient(api.app)
    assert c.post("/api/import/demo/demo").status_code == 200
    c.post("/api/run", json={"user": "test"})
    p = c.get("/api/demo/proof").json()
    assert p["payments"] == 400
    assert p["rule_only"]["lines"] < p["matchpay"]["proposed"] <= p["payments"]
    t = p["truth"]
    assert t["dataset"] == "demo" and t["rule"]["correct"] == t["rule"]["n"]
    assert t["confident"]["correct"] / t["confident"]["n"] >= 0.99
    assert t["review_top"]["n"] > 0


def test_vps_seed_bi_tables_and_engine_logs():
    from fastapi.testclient import TestClient
    from matchpay.api import app

    c = TestClient(app)
    assert c.post("/api/import/demo/vps").status_code == 200
    assert c.post("/api/run", json={"user": "admin"}).status_code == 200
    proof = c.get("/api/demo/proof").json()
    assert proof["payments"] == 8
    assert proof["truth"]["dataset"] == "vps"
    assert proof["truth"]["exact"] == {"n": 10, "correct": 10}

    vps = c.get("/api/vps/proof").json()
    assert vps["available"] is True
    assert len(vps["channels"]) == 5
    assert vps["meta"]["matched_ok"] == 10
    assert vps["meta"]["matched_total"] == 10

    bi = c.get("/api/bi/tables").json()
    assert bi["loaded"] is True and bi["ran"] is True
    assert bi["kpis"]["ledger_ok"] is True
    assert len(bi["tables"]["fact_payment_match"]) == 10
    assert len(bi["tables"]["dim_customer"]) == 6

    logs = c.get("/api/engine/logs").json()
    assert logs["summary"]["ledger_ok"] is True
    assert len(logs["trace"]) >= 7
    assert len(logs["audit"]) > 0
