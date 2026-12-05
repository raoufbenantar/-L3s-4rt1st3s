"""Data extraction — paginated fetching of Odoo records via XML-RPC.

Phase 2 extract module: yields batches of raw records from Odoo using
incremental ``write_date`` domain filtering.
"""

from __future__ import annotations

import datetime
import logging
from typing import Any, Iterator, Optional

from odoo_etl.client import OdooClient
from odoo_etl.schema import ModelSchema

logger = logging.getLogger(__name__)


def extract_records(
    client: OdooClient,
    model_name: str,
    schema: ModelSchema,
    *,
    since: Optional[datetime.datetime] = None,
    batch_size: int = 1000,
) -> Iterator[list[dict[str, Any]]]:
    """Yield batches of raw records from *model_name*.

    Supports incremental extraction by filtering on ``write_date`` when
    *since* is provided.

    Args:
        client: Authenticated Odoo client.
        model_name: Technical model name.
        schema: Model schema (used to determine available fields).
        since: If set, only records with ``write_date > since`` are fetched.
            When ``None``, a full (non-incremental) sync is performed.
        batch_size: Max records per RPC call.

    Yields:
        Lists of raw record dicts (each ``batch_size`` or fewer).
    """
    # Build field list from schema — always include id and write_date
    fields = set(schema.fields.keys())
    fields.add("id")
    has_write_date = "write_date" in schema.fields
    if has_write_date:
        fields.add("write_date")
    fields_list = sorted(fields)  # deterministic ordering

    # Build domain for incremental sync
    domain: list[Any] = []
    if since is not None and has_write_date:
        # Odoo expects a naive-UTC string in the domain
        since_str = since.strftime("%Y-%m-%d %H:%M:%S")
        domain = [["write_date", ">=", since_str]]
    elif since is not None and not has_write_date:
        logger.warning(
            "Model %s has no write_date field — performing full sync",
            model_name,
        )

    offset = 0
    while True:
        logger.debug(
            "Fetching %s offset=%d limit=%d domain=%s",
            model_name,
            offset,
            batch_size,
            domain,
        )
        batch = client.search_read(
            model_name,
            domain=domain,
            fields=fields_list,
            offset=offset,
            limit=batch_size,
            order="id",
        )

        if not batch:
            break

        yield batch
        offset += len(batch)

        # If we got fewer records than requested, this is the last page
        if len(batch) < batch_size:
            break


def max_write_date(records: list[dict[str, Any]]) -> Optional[datetime.datetime]:
    """Return the maximum ``write_date`` across *records*.

    Args:
        records: Raw record dicts (from :func:`extract_records`).

    Returns:
        Timezone-aware UTC datetime of the latest ``write_date``,
        or ``None`` if no record has a parseable ``write_date``.
    """
    max_ts: Optional[datetime.datetime] = None

    for rec in records:
        wd = rec.get("write_date")
        if not wd:
            continue
        try:
            if isinstance(wd, datetime.datetime):
                ts = wd
                if ts.tzinfo is None:
                    ts = ts.replace(tzinfo=datetime.timezone.utc)
            elif isinstance(wd, str):
                ts = datetime.datetime.strptime(wd, "%Y-%m-%d %H:%M:%S")
                ts = ts.replace(tzinfo=datetime.timezone.utc)
            else:
                continue

            if max_ts is None or ts > max_ts:
                max_ts = ts
        except (ValueError, TypeError):
            logger.debug("Failed to parse write_date: %r", wd)

    return max_ts
