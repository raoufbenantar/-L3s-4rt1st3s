"""Odoo type → SQL type mappings.

Provides both an in-memory SQLAlchemy-type reference and a raw DDL string
function so downstream code can choose its preferred path.
"""

from __future__ import annotations

from typing import Callable, FrozenSet, Union

from sqlalchemy import Boolean, Date, DateTime, Integer, Numeric, Text
from sqlalchemy.types import TypeEngine

# Each value is a callable (type or factory) that returns a SQLAlchemy
# TypeEngine instance usable for Column construction.
_SAType = Union[type[TypeEngine], Callable[[], TypeEngine]]

TYPE_MAP: dict[str, _SAType] = {
    "integer": Integer,
    "float": lambda: Numeric(16, 4),
    "monetary": lambda: Numeric(16, 4),
    "boolean": Boolean,
    "char": Text,
    "text": Text,
    "html": Text,
    "selection": Text,
    "date": Date,
    "datetime": lambda: DateTime(timezone=True),
    "many2one": Integer,
    "one2many": Text,
    "many2many": Text,
}

# Relational Odoo types whose payload is an ID (many2one) or serialised ids.
RELATIONAL_TYPES: FrozenSet[str] = frozenset({"many2one", "one2many", "many2many"})

# Binary types that are typically excluded from schema discovery.
BINARY_TYPES: FrozenSet[str] = frozenset({"binary"})


def _ddl_for_type(odoo_type: str) -> str:
    """Return the canonical DDL string for a single Odoo type."""
    _ddl_map: dict[str, str] = {
        "integer": "INTEGER",
        "many2one": "INTEGER",
        "float": "NUMERIC(16, 4)",
        "monetary": "NUMERIC(16, 4)",
        "boolean": "BOOLEAN",
        "datetime": "TIMESTAMP WITH TIME ZONE",
        "date": "DATE",
        "char": "TEXT",
        "text": "TEXT",
        "html": "TEXT",
        "selection": "TEXT",
        "one2many": "TEXT",
        "many2many": "TEXT",
    }
    return _ddl_map.get(odoo_type, "TEXT")


def odoo_type_to_sql_ddl(odoo_type: str) -> str:
    """Map an Odoo field type string to a raw SQL DDL type string.

    This is used when generating ``CREATE TABLE`` statements without going
    through SQLAlchemy's type system (Phase 2 DDL stage).

    Args:
        odoo_type: The ``type`` value returned by ``fields_get``.

    Returns:
        An SQL type keyword or expression (e.g. ``INTEGER``, ``NUMERIC(16, 4)``).
        Unknown types fall back to ``TEXT``.
    """
    return _ddl_for_type(odoo_type)
