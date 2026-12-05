"""Auto target schema management — CREATE / ALTER tables from Odoo model schemas.

Phase 2 DDL module: manages the sync-state table and evolves target tables
to match a discovered :class:`ModelSchema`.
"""

from __future__ import annotations

import logging
import re
from typing import Any

from sqlalchemy import Engine, inspect, text

from odoo_etl.schema import ModelSchema
from odoo_etl.types import odoo_type_to_sql_ddl

logger = logging.getLogger(__name__)

# Pattern for safe SQL identifiers (table / column names)
_SAFE_ID_RE = re.compile(r"^[a-zA-Z_][a-zA-Z0-9_]*$")


def _safe_id(name: str) -> str:
    """Validate and return *name* as a safe unquoted SQL identifier.

    Raises:
        ValueError: If *name* contains characters other than
            ``[a-zA-Z0-9_]`` or does not start with a letter or underscore.
    """
    if not _SAFE_ID_RE.match(name):
        raise ValueError(f"Unsafe SQL identifier: {name!r}")
    return name





def _is_postgres(engine: Engine) -> bool:
    """Return ``True`` when the engine targets PostgreSQL."""
    return engine.dialect.name == "postgresql"


def _quote(engine: Engine, name: str) -> str:
    """Return a dialect-appropriate quoted identifier."""
    _safe_id(name)
    return engine.dialect.identifier_preparer.quote(name)


# ---------------------------------------------------------------------------
# Sync state table
# ---------------------------------------------------------------------------


def ensure_sync_state_table(engine: Engine) -> None:
    """Create ``etl_sync_state`` table if it does not exist.

    Columns:
        model_name ``TEXT PRIMARY KEY``
        last_sync_timestamp ``TIMESTAMP WITH TIME ZONE``
        updated_at ``TIMESTAMP WITH TIME ZONE``

    Uses ``CREATE TABLE IF NOT EXISTS`` with portable SQL types.
    The ``TIMESTAMP WITH TIME ZONE`` type is accepted by both PostgreSQL
    and SQLite (as type affinity).
    """
    identifier = _safe_id("etl_sync_state")
    sql = f"""
        CREATE TABLE IF NOT EXISTS {identifier} (
            model_name TEXT PRIMARY KEY,
            last_sync_timestamp TIMESTAMP WITH TIME ZONE,
            updated_at TIMESTAMP WITH TIME ZONE
        )
    """
    with engine.begin() as conn:
        conn.execute(text(sql))
    logger.info("Sync state table ensured: etl_sync_state")


# ---------------------------------------------------------------------------
# Target schema sync
# ---------------------------------------------------------------------------


def _ddl_for_field(
    engine: Engine,
    odoo_type: str,
    *,
    is_postgres: bool,
) -> str:
    """Return the DDL type string for *odoo_type* with dialect awareness.

    Uses ``JSONB`` for x2many on PostgreSQL, ``TEXT`` otherwise.
    Delegates standard types to :func:`odoo_type_to_sql_ddl`.
    """
    if odoo_type in ("one2many", "many2many"):
        return "JSONB" if is_postgres else "TEXT"
    return odoo_type_to_sql_ddl(odoo_type)


def _columns_for_schema(
    engine: Engine,
    schema: ModelSchema,
    *,
    is_postgres: bool,
) -> list[tuple[str, str]]:
    """Build a list of ``(column_name, ddl_type)`` tuples for *schema*.

    Includes synthetic ``{field}_name`` TEXT companion columns for each
    many2one field.
    """
    cols: list[tuple[str, str]] = [("id", "INTEGER PRIMARY KEY")]
    for field_name, field_meta in schema.fields.items():
        if field_name == "id":
            continue
        ddl_type = _ddl_for_field(engine, field_meta.odoo_type, is_postgres=is_postgres)
        cols.append((field_name, ddl_type))
        if field_meta.odoo_type == "many2one":
            cols.append((f"{field_name}_name", "TEXT"))
    return cols


def sync_target_schema(engine: Engine, table_name: str, schema: ModelSchema) -> None:
    """Create or alter *table_name* to match *schema*.

    If the table does not exist, a ``CREATE TABLE`` is issued with
    ``id INTEGER PRIMARY KEY`` and columns derived from *schema*.

    If the table exists, ``ALTER TABLE ADD COLUMN`` is used for any missing
    columns.  Columns are not dropped or re-typed.

    Args:
        engine: SQLAlchemy engine connected to the target database.
        table_name: Target table name (validated for safety).
        schema: The discovered Odoo model schema.

    Raises:
        ValueError: If *table_name* or any column name is unsafe.
    """
    safe_table = _safe_id(table_name)
    is_pg = _is_postgres(engine)
    expected_cols = _columns_for_schema(engine, schema, is_postgres=is_pg)

    inspector = inspect(engine)
    table_exists = inspector.has_table(table_name)

    if not table_exists:
        _create_table(engine, safe_table, expected_cols)
        return

    # Table exists — add missing columns
    existing = {c["name"] for c in inspector.get_columns(table_name)}
    missing = [(name, ddl) for name, ddl in expected_cols if name not in existing]
    if not missing:
        logger.debug("Table %s is up-to-date (%d columns)", table_name, len(existing))
        return

    q = _quote(engine, safe_table)
    with engine.begin() as conn:
        for col_name, col_ddl in missing:
            safe_col = _quote(engine, col_name)
            sql = f"ALTER TABLE {q} ADD COLUMN {safe_col} {col_ddl}"
            conn.execute(text(sql))
            logger.info("Added column %s.%s %s", table_name, col_name, col_ddl)


def _create_table(
    engine: Engine,
    safe_table_name: str,
    columns: list[tuple[str, str]],
) -> None:
    """Execute ``CREATE TABLE`` with the given columns.

    The table is created with ``id INTEGER PRIMARY KEY`` as the first column.
    All identifiers have been pre-validated.
    """
    q = _quote(engine, safe_table_name)
    col_defs = ", ".join(
        f"{_quote(engine, name)} {ddl}" for name, ddl in columns
    )
    sql = f"CREATE TABLE {q} ({col_defs})"

    with engine.begin() as conn:
        conn.execute(text(sql))

    logger.info(
        "Created table %s (%d columns)",
        safe_table_name,
        len(columns),
    )


# Public aliases — safe for cross-module use
safe_identifier = _safe_id
quote_identifier = _quote
