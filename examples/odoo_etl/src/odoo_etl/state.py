"""Sync-state persistence — track last successful sync timestamp per model.

Phase 2 state module: stores and retrieves the ``write_date`` watermark
for incremental syncing.
"""

from __future__ import annotations

import datetime
import logging
from typing import Optional

from sqlalchemy import Engine, text

from odoo_etl.ddl import safe_identifier, quote_identifier

logger = logging.getLogger(__name__)

_TABLE = "etl_sync_state"


def get_last_sync(engine: Engine, model_name: str) -> Optional[datetime.datetime]:
    """Return the last-successful-sync timestamp for *model_name*.

    Args:
        engine: Target database engine.
        model_name: Odoo technical model name (e.g. ``res.partner``).

    Returns:
        Timezone-aware UTC :class:`~datetime.datetime` or ``None``
        if no sync has been recorded.
    """
    sql = text(
        f"SELECT last_sync_timestamp FROM {_TABLE} WHERE model_name = :model_name"
    )
    with engine.connect() as conn:
        row = conn.execute(sql, {"model_name": model_name}).fetchone()
        if row is None:
            return None
        val = row[0]
        return _coerce_tz_aware(val)


def set_last_sync(
    engine: Engine,
    model_name: str,
    ts: datetime.datetime,
) -> None:
    """Upsert the last-sync timestamp for *model_name*.

    If a row exists it is updated; otherwise a new row is inserted.

    Uses ``ON CONFLICT`` on PostgreSQL / SQLite, and a DELETE+INSERT
    fallback for other dialects.

    Args:
        engine: Target database engine.
        model_name: Odoo technical model name.
        ts: Timezone-aware UTC datetime.
    """
    now = datetime.datetime.now(datetime.timezone.utc)
    dialect = engine.dialect.name

    if dialect in ("postgresql", "sqlite"):
        _upsert_on_conflict(engine, model_name, ts, now)
    else:
        _upsert_delete_insert(engine, model_name, ts, now)

    logger.debug("Sync state updated for %s: %s", model_name, ts)


# ---------------------------------------------------------------------------
# Dialect-specific upsert implementations
# ---------------------------------------------------------------------------


def _upsert_on_conflict(
    engine: Engine,
    model_name: str,
    ts: datetime.datetime,
    now: datetime.datetime,
) -> None:
    """Upsert using ``INSERT … ON CONFLICT (model_name) DO UPDATE SET …``."""
    sql = text(
        f"""
        INSERT INTO {_TABLE} (model_name, last_sync_timestamp, updated_at)
        VALUES (:model_name, :ts, :now)
        ON CONFLICT (model_name) DO UPDATE SET
            last_sync_timestamp = :ts2,
            updated_at = :now2
        """
    )
    with engine.begin() as conn:
        conn.execute(
            sql,
            {
                "model_name": model_name,
                "ts": ts,
                "now": now,
                "ts2": ts,
                "now2": now,
            },
        )


def _upsert_delete_insert(
    engine: Engine,
    model_name: str,
    ts: datetime.datetime,
    now: datetime.datetime,
) -> None:
    """Fallback: DELETE existing row then INSERT new one."""
    q = quote_identifier(engine, _TABLE)
    del_sql = text(f"DELETE FROM {q} WHERE model_name = :model_name")
    ins_sql = text(
        f"INSERT INTO {q} (model_name, last_sync_timestamp, updated_at) "
        "VALUES (:model_name, :ts, :now)"
    )
    with engine.begin() as conn:
        conn.execute(del_sql, {"model_name": model_name})
        conn.execute(ins_sql, {"model_name": model_name, "ts": ts, "now": now})


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


def _coerce_tz_aware(val: object) -> Optional[datetime.datetime]:
    """Convert *val* to a timezone-aware UTC datetime if possible."""
    if val is None:
        return None
    if isinstance(val, datetime.datetime):
        if val.tzinfo is None:
            return val.replace(tzinfo=datetime.timezone.utc)
        return val
    if isinstance(val, str):
        try:
            dt = datetime.datetime.fromisoformat(val)
            if dt.tzinfo is None:
                dt = dt.replace(tzinfo=datetime.timezone.utc)
            return dt
        except ValueError:
            logger.warning("Cannot parse last_sync_timestamp value: %r", val)
            return None
    logger.warning("Unexpected last_sync_timestamp type: %s", type(val).__name__)
    return None
