"""Record normalization — convert Odoo raw records to clean Python types.

Phase 2: normalizer transforms raw Odoo XML-RPC output into types suitable
for SQL insertion (None for missing, parsed dates, JSON for x2many, etc.).
"""

from __future__ import annotations

import datetime
import json
import logging
from typing import Any

from odoo_etl.schema import ModelSchema

logger = logging.getLogger(__name__)


def clean_record(raw: dict[str, Any], schema: ModelSchema) -> dict[str, Any]:
    """Normalise a single raw Odoo record dict into cleaned types.

    Rules
    -----
    * Odoo ``False`` → Python ``None`` (except for boolean fields)
    * many2one ``[id, name]`` → ``int`` *id* plus companion ``{field}_name``
    * one2many / many2many list → JSON string
    * datetime (naive UTC) → timezone-aware UTC :class:`~datetime.datetime`
    * date string → :class:`~datetime.date`
    * Keys not in *schema* are dropped (except ``id``)
    * Bad values are replaced with ``None`` (logged at debug)

    Args:
        raw: Record dict from Odoo ``search_read`` / ``search_read``.
        schema: :class:`ModelSchema` describing the target model.

    Returns:
        Cleaned record dict safe for SQL parameter binding.
    """
    cleaned: dict[str, Any] = {}

    for key, value in raw.items():
        # Always allow id through
        if key == "id":
            cleaned[key] = value
            continue

        # Skip keys not declared in the schema
        field_meta = schema.fields.get(key)
        if field_meta is None:
            continue

        odoo_type = field_meta.odoo_type

        try:
            cleaned[key] = _normalize_value(key, value, odoo_type)

            # Emit companion _name for many2one fields
            if odoo_type == "many2one":
                companion = _normalize_many2one_name(value)
                cleaned[f"{key}_name"] = companion
        except Exception:
            logger.debug("Failed to normalize %s=%r (type=%s)", key, value, odoo_type)
            cleaned[key] = None
            if odoo_type == "many2one":
                cleaned[f"{key}_name"] = None

    return cleaned


def clean_records(
    raw_records: list[dict[str, Any]],
    schema: ModelSchema,
) -> list[dict[str, Any]]:
    """Normalise a list of raw Odoo records.

    Args:
        raw_records: List of raw record dicts.
        schema: :class:`ModelSchema` describing the target model.

    Returns:
        List of cleaned record dicts.
    """
    return [clean_record(r, schema) for r in raw_records]


# ---------------------------------------------------------------------------
# Internal helpers
# ---------------------------------------------------------------------------


def _normalize_value(key: str, value: Any, odoo_type: str) -> Any:
    """Normalise a single field value based on its Odoo type."""
    # None / already-null → always None
    if value is None:
        return None

    # Odoo False → None for non-boolean types
    if value is False and odoo_type != "boolean":
        return None

    if odoo_type == "boolean":
        # Keep False as-is for booleans
        return bool(value)

    if odoo_type == "many2one":
        return _normalize_many2one_id(value)

    if odoo_type in ("one2many", "many2many"):
        if isinstance(value, (list, tuple)):
            return json.dumps(value)
        return json.dumps([])  # fallback for unexpected format

    if odoo_type == "datetime":
        return _parse_odoo_datetime(value)

    if odoo_type == "date":
        return _parse_odoo_date(value)

    # integer / float / monetary / char / text / html / selection
    return value


def _normalize_many2one_id(value: Any) -> int | None:
    """Extract the integer id from a many2one value."""
    if isinstance(value, (list, tuple)):
        try:
            return int(value[0])
        except (TypeError, ValueError, IndexError):
            return None
    if isinstance(value, int):
        return value
    # False, None, or anything else → None
    return None


def _normalize_many2one_name(value: Any) -> str | None:
    """Extract the display name from a many2one value."""
    if isinstance(value, (list, tuple)) and len(value) > 1 and value[1] is not False:
        return str(value[1]) if value[1] is not None else None
    return None


def _parse_odoo_datetime(value: Any) -> datetime.datetime | None:
    """Parse an Odoo naive-UTC datetime string to a timezone-aware UTC datetime."""
    if isinstance(value, datetime.datetime):
        # Already a datetime object (e.g. from some RPC wrappers)
        if value.tzinfo is None:
            return value.replace(tzinfo=datetime.timezone.utc)
        return value
    if not isinstance(value, str):
        return None
    try:
        # Odoo format: "2024-01-15 12:30:00"
        dt = datetime.datetime.strptime(value, "%Y-%m-%d %H:%M:%S")
        return dt.replace(tzinfo=datetime.timezone.utc)
    except ValueError:
        pass
    # Try ISO format as fallback
    try:
        dt = datetime.datetime.fromisoformat(value)
        if dt.tzinfo is None:
            dt = dt.replace(tzinfo=datetime.timezone.utc)
        return dt
    except ValueError:
        return None


def _parse_odoo_date(value: Any) -> datetime.date | None:
    """Parse an Odoo date string to a :class:`~datetime.date`."""
    if isinstance(value, datetime.date) and not isinstance(value, datetime.datetime):
        return value
    if isinstance(value, datetime.datetime):
        return value.date()
    if not isinstance(value, str):
        return None
    try:
        return datetime.datetime.strptime(value, "%Y-%m-%d").date()
    except ValueError:
        return None
