"""Data loading — upsert cleaned records into target tables.

Phase 2 load module: uses ``INSERT … ON CONFLICT`` (PostgreSQL / SQLite 3.24+)
or a DELETE + INSERT fallback for older databases.
"""

from __future__ import annotations

import logging
from typing import Any

from sqlalchemy import Engine, text

from odoo_etl.ddl import safe_identifier as _safe_id, quote_identifier as _quote

logger = logging.getLogger(__name__)


def upsert_records(engine: Engine, table_name: str, records: list[dict[str, Any]]) -> int:
    """Upsert *records* into *table_name*.

    On PostgreSQL and SQLite 3.24+, uses ``INSERT … ON CONFLICT (id) DO UPDATE``.
    On older databases a DELETE + INSERT fallback is used.

    Args:
        engine: Target database engine.
        table_name: Target table name (validated for safety).
        records: Cleaned record dicts.  Each dict must include ``id``.

    Returns:
        Number of records written.

    Raises:
        ValueError: If *table_name* or any column name is unsafe.
    """
    if not records:
        return 0

    safe_table = _safe_id(table_name)
    q_table = _quote(engine, safe_table)

    # Collect all column names across all records (union)
    all_keys: set[str] = set()
    for rec in records:
        all_keys.update(rec.keys())
    # Ensure id is first for deterministic SQL
    columns = ["id"] + sorted(k for k in all_keys if k != "id")

    _validate_columns(columns)

    dialect = engine.dialect.name

    if dialect == "postgresql" or dialect == "sqlite":
        n = _upsert_on_conflict(engine, q_table, columns, records)
    else:
        n = _upsert_delete_insert(engine, q_table, columns, records)

    logger.debug("Upserted %d records into %s", n, table_name)
    return n


# ---------------------------------------------------------------------------
# Implementation variants
# ---------------------------------------------------------------------------


def _upsert_on_conflict(
    engine: Engine,
    q_table: str,
    columns: list[str],
    records: list[dict[str, Any]],
) -> int:
    """UPSERT using ``INSERT … ON CONFLICT (id) DO UPDATE SET …``."""
    set_cols = [c for c in columns if c != "id"]

    q_cols = ", ".join(f"{_quote(engine, c)}" for c in columns)
    q_params = ", ".join(f":{c}" for c in columns)
    q_set = ", ".join(
        f"{_quote(engine, c)} = excluded.{_quote(engine, c)}" for c in set_cols
    )

    sql = text(
        f"INSERT INTO {q_table} ({q_cols}) VALUES ({q_params}) "
        f"ON CONFLICT (id) DO UPDATE SET {q_set}"
    )

    with engine.begin() as conn:
        conn.execute(sql, records)

    return len(records)


def _upsert_delete_insert(
    engine: Engine,
    q_table: str,
    columns: list[str],
    records: list[dict[str, Any]],
) -> int:
    """Fallback UPSERT: DELETE existing rows, then INSERT new ones.

    This is not atomic but works on any SQL database.
    """
    q_cols = ", ".join(f"{_quote(engine, c)}" for c in columns)
    q_params = ", ".join(f":{c}" for c in columns)

    ids = [r["id"] for r in records]
    # Build placeholders for the IN clause
    id_placeholders = ", ".join(f":_del_{i}" for i in range(len(ids)))
    del_params = {f"_del_{i}": ids[i] for i in range(len(ids))}

    del_sql = text(f"DELETE FROM {q_table} WHERE id IN ({id_placeholders})")
    ins_sql = text(
        f"INSERT INTO {q_table} ({q_cols}) VALUES ({q_params})"
    )

    with engine.begin() as conn:
        conn.execute(del_sql, del_params)
        conn.execute(ins_sql, records)

    return len(records)


# ---------------------------------------------------------------------------
# Identifier validation
# ---------------------------------------------------------------------------


def _validate_columns(columns: list[str]) -> None:
    """Validate every column name is safe for SQL."""
    for col in columns:
        _safe_id(col)
