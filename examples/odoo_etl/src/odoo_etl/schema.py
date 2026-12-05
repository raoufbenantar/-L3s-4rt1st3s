"""Schema discovery — introspect Odoo models and fields via XML-RPC.

Phase 1 delivers the introspection primitives; Phase 2 will consume them
to build normalizer and DDL pipelines.
"""

from __future__ import annotations

import logging
from dataclasses import dataclass, field
from typing import Any, Optional

from odoo_etl.client import OdooClient
from odoo_etl.errors import OdooAccessError, OdooConnectionError

logger = logging.getLogger(__name__)


@dataclass
class FieldMeta:
    """Metadata for a single Odoo field."""

    name: str
    """Technical field name (e.g. ``x_custom_field``)."""

    odoo_type: str
    """Odoo field type string (e.g. ``many2one``, ``char``)."""

    store: bool = True
    """Whether the field is stored in the database."""

    relation: Optional[str] = None
    """For relational fields, the target model name (e.g. ``res.partner``)."""

    string: Optional[str] = None
    """Human-readable label as defined in Odoo."""


@dataclass
class ModelSchema:
    """Full schema for one Odoo model."""

    model_name: str
    """Technical model name (e.g. ``sale.order``)."""

    fields: dict[str, FieldMeta] = field(default_factory=dict)
    """Field name → :class:`FieldMeta` mapping."""


def discover_model_schema(
    client: OdooClient,
    model_name: str,
    *,
    stored_only: bool = True,
    exclude_types: frozenset[str] | None = None,
) -> ModelSchema:
    """Introspect *model_name* via ``fields_get`` and return a :class:`ModelSchema`.

    Args:
        client: Authenticated Odoo client.
        model_name: Technical model name.
        stored_only: When ``True`` (default), only include fields for which
            ``store=True``. The ``id`` field is always included when present.
        exclude_types: Field types to exclude (e.g. ``{"binary"}``).
            Defaults to ``frozenset({"binary"})``. Pass an empty frozenset
            to include all types.

    Returns:
        A :class:`ModelSchema` populated with field metadata.

    Raises:
        OdooConnectionError: If the RPC call fails.
        OdooAccessError: If the user lacks permission to read the model.
    """
    if exclude_types is None:
        exclude_types = frozenset({"binary"})

    attributes: list[str] = ["type", "store", "relation", "string"]
    raw: dict[str, dict[str, Any]] = client.fields_get(model_name, attributes=attributes)

    fields: dict[str, FieldMeta] = {}
    for field_name, attrs in raw.items():
        odoo_type = attrs.get("type", "unknown")
        # Treat missing/store=True as "stored" per architecture safe default.
        store = attrs.get("store", True)
        if stored_only and not store and field_name != "id":
            continue
        if field_name != "id" and odoo_type in exclude_types:
            continue
        fields[field_name] = FieldMeta(
            name=field_name,
            odoo_type=odoo_type,
            store=bool(store),
            relation=attrs.get("relation"),
            string=attrs.get("string"),
        )

    return ModelSchema(model_name=model_name, fields=fields)


def list_persistent_models(
    client: OdooClient,
    *,
    domain_extra: Optional[list[Any]] = None,
) -> list[str]:
    """Return the technical names of all active non-transient models.

    Queries ``ir.model`` with a domain filtering out ``transient=True``.

    Args:
        client: Authenticated Odoo client.
        domain_extra: Additional domain clauses to append
            (e.g. ``[["model", "not like", "ir.%"]]``).

    Returns:
        Sorted list of model technical names.

    Raises:
        OdooConnectionError: On RPC failure (server unreachable / timeout).
        OdooAccessError: If the user lacks read access on ``ir.model``.
    """
    base_domain: list[Any] = [["transient", "=", False]]
    if domain_extra:
        base_domain.extend(domain_extra)

    try:
        records = client.search_read(
            "ir.model",
            domain=base_domain,
            fields=["model"],
            limit=0,  # no limit
        )
    except OdooAccessError:
        # Re-raise access errors as-is — caller can handle distinctly
        raise
    except OdooConnectionError:
        # Re-raise connection errors — don't conflate with permission
        raise
    except Exception as exc:
        raise OdooConnectionError(
            f"Failed to list models from ir.model: {exc}"
        ) from exc

    models: list[str] = sorted(
        r["model"] for r in records if isinstance(r.get("model"), str)
    )
    return models


def table_name_for_model(model_name: str) -> str:
    """Convert an Odoo model name to a legal SQL table name.

    Replaces ``.`` with ``_``.

    Args:
        model_name: Odoo technical name (e.g. ``sale.order.line``).

    Returns:
        Table name (e.g. ``sale_order_line``).
    """
    return model_name.replace(".", "_")
