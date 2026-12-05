"""Orchestration — full-model and multi-model sync pipelines.

Phase 2 pipeline module: ties together schema discovery, DDL sync,
incremental extraction, normalisation, loading, and state tracking.
"""

from __future__ import annotations

import logging
from dataclasses import dataclass, field
from typing import Any, Optional

from sqlalchemy import create_engine
from sqlalchemy.engine import make_url

from odoo_etl.client import OdooClient
from odoo_etl.config import Config
from odoo_etl.ddl import ensure_sync_state_table, sync_target_schema
from odoo_etl.errors import OdooAccessError, OdooConnectionError, OdooETLError
from odoo_etl.extract import extract_records, max_write_date
from odoo_etl.load import upsert_records
from odoo_etl.normalizer import clean_records
from odoo_etl.schema import (
    ModelSchema,
    discover_model_schema,
    list_persistent_models,
    table_name_for_model,
)
from odoo_etl.state import get_last_sync, set_last_sync

logger = logging.getLogger(__name__)


@dataclass
class SyncResult:
    """Outcome of syncing a single Odoo model."""

    model_name: str
    """Technical model name (e.g. ``sale.order``)."""

    records_processed: int = 0
    """Number of records upserted during this sync."""

    status: str = "success"
    """One of ``"success"``, ``"error"``, or ``"skipped"``."""

    error: Optional[str] = None
    """Error message if *status* is ``"error"``."""


# ---------------------------------------------------------------------------
# Single-model sync
# ---------------------------------------------------------------------------


def run_model_sync(
    client: OdooClient,
    engine: Any,
    model_name: str,
    *,
    batch_size: int = 1000,
) -> SyncResult:
    """Run the full ETL pipeline for a single Odoo model.

    Flow:
    ::

        discover schema → sync DDL → get last_sync →
        extract batches → clean → upsert → track max write_date →
        set_last_sync (only after all batches succeed)

    Args:
        client: Authenticated Odoo client.
        engine: Target database engine.
        model_name: Technical model name.
        batch_size: Records per RPC page.

    Returns:
        :class:`SyncResult` summarising the outcome.
    """
    logger.info("Starting sync for model: %s", model_name)

    try:
        schema: ModelSchema = discover_model_schema(client, model_name)
    except OdooAccessError:
        logger.warning("Access denied for model %s — skipping", model_name)
        return SyncResult(
            model_name=model_name,
            status="skipped",
            error="Access denied / abstract model",
        )
    except (OdooConnectionError, OdooETLError) as exc:
        logger.error("Failed to discover schema for %s: %s", model_name, exc)
        return SyncResult(
            model_name=model_name,
            status="error",
            error=str(exc),
        )
    except Exception as exc:
        logger.error("Unexpected error discovering schema for %s: %s", model_name, exc)
        return SyncResult(
            model_name=model_name,
            status="error",
            error=str(exc),
        )

    table_name = table_name_for_model(model_name)

    try:
        sync_target_schema(engine, table_name, schema)
    except Exception as exc:
        logger.error("Failed to sync DDL for %s: %s", table_name, exc)
        return SyncResult(
            model_name=model_name,
            status="error",
            error=f"DDL sync failed: {exc}",
        )

    since = get_last_sync(engine, model_name)
    if since:
        logger.info("Incremental sync for %s since %s", model_name, since)

    records_processed = 0
    max_ts: Optional[Any] = None

    try:
        for batch in extract_records(
            client,
            model_name,
            schema,
            since=since,
            batch_size=batch_size,
        ):
            cleaned = clean_records(batch, schema)
            n = upsert_records(engine, table_name, cleaned)
            records_processed += n

            batch_max = max_write_date(batch)
            if batch_max and (max_ts is None or batch_max > max_ts):
                max_ts = batch_max
    except Exception as exc:
        if isinstance(exc, OdooAccessError):
            logger.warning("Access denied during extract for %s — skipping", model_name)
            return SyncResult(
                model_name=model_name,
                records_processed=records_processed,
                status="skipped",
                error="Access denied during extraction",
            )
        # Heuristic: abstract / nonexistent models
        msg = str(exc)
        if any(kw in msg.lower() for kw in ("abstract", "does not exist", "invalid model", "not readable")):
            logger.warning("Model %s appears abstract or unreadable — skipping", model_name)
            return SyncResult(
                model_name=model_name,
                records_processed=records_processed,
                status="skipped",
                error=msg,
            )
        logger.error("Sync failed for %s: %s", model_name, exc)
        return SyncResult(
            model_name=model_name,
            records_processed=records_processed,
            status="error",
            error=str(exc),
        )

    # Advance watermark only after all batches succeeded
    if max_ts is not None:
        try:
            set_last_sync(engine, model_name, max_ts)
        except Exception as exc:
            logger.error("Failed to persist sync state for %s: %s", model_name, exc)
            return SyncResult(
                model_name=model_name,
                records_processed=records_processed,
                status="error",
                error=f"State persistence failed: {exc}",
            )

    logger.info(
        "Sync complete for %s: %d records processed",
        model_name,
        records_processed,
    )
    return SyncResult(
        model_name=model_name,
        records_processed=records_processed,
        status="success",
    )


# ---------------------------------------------------------------------------
# Multi-model pipeline
# ---------------------------------------------------------------------------


def run_pipeline(config: Config) -> list[SyncResult]:
    """Execute the ETL pipeline for all (or specified) Odoo models.

    Steps:
        1. Create target engine.
        2. Ensure sync-state table.
        3. Authenticate Odoo client.
        4. Determine model list (config.models or auto-discover).
        5. Sync each model, collecting results.
        6. Return results (caller should check for errors).

    Args:
        config: ETL configuration.

    Returns:
        List of :class:`SyncResult`, one per model.
    """
    url = make_url(config.target_database_url)
    logger.info(
        "Pipeline starting with target=%s",
        url.render_as_string(hide_password=True),
    )

    engine = create_engine(config.target_database_url)
    try:
        ensure_sync_state_table(engine)

        with OdooClient.from_config(config) as client:
            models: list[str] = []
            if config.models is not None:
                models = config.models
            else:
                try:
                    models = list_persistent_models(client)
                    logger.info("Discovered %d persistent models", len(models))
                except OdooAccessError as exc:
                    raise OdooAccessError(
                        "Could not auto-discover models from ir.model — "
                        "please specify --models explicitly."
                    ) from exc
                except OdooConnectionError as exc:
                    raise OdooConnectionError(
                        "Could not reach Odoo for model auto-discovery — "
                        "please specify --models explicitly."
                    ) from exc

                if not models:
                    logger.warning("No models discovered — nothing to sync")
                    return []

            results: list[SyncResult] = []
            for model_name in models:
                result = run_model_sync(
                    client,
                    engine,
                    model_name,
                    batch_size=config.batch_size,
                )
                results.append(result)

            return results
    finally:
        engine.dispose()
