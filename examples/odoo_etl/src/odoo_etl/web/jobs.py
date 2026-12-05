"""In-memory job store and background runner for ETL sync jobs."""

from __future__ import annotations

import logging
import threading
import uuid
from dataclasses import dataclass, field
from typing import Any, Optional

from odoo_etl.web.sanitize import sanitize_error

logger = logging.getLogger(__name__)


@dataclass
class JobStatus:
    """Tracks the state of a background sync job."""

    job_id: str
    state: str = "pending"  # pending | running | completed | failed
    results: list[dict[str, Any]] = field(default_factory=list)
    current_model: Optional[str] = None
    models_total: int = 0
    models_done: int = 0
    error: Optional[str] = None


class JobStore:
    """Thread-safe in-memory job store."""

    def __init__(self) -> None:
        self._jobs: dict[str, JobStatus] = {}
        self._lock = threading.Lock()

    def create(self) -> JobStatus:
        job_id = uuid.uuid4().hex[:12]
        job = JobStatus(job_id=job_id)
        with self._lock:
            self._jobs[job_id] = job
        return job

    def get(self, job_id: str) -> Optional[JobStatus]:
        with self._lock:
            return self._jobs.get(job_id)

    def update(self, job_id: str, **kwargs: Any) -> None:
        with self._lock:
            job = self._jobs.get(job_id)
            if job is None:
                return
            for k, v in kwargs.items():
                if hasattr(job, k):
                    setattr(job, k, v)

    def to_dict(self, job: JobStatus) -> dict[str, Any]:
        return {
            "job_id": job.job_id,
            "state": job.state,
            "results": job.results,
            "current_model": job.current_model,
            "models_total": job.models_total,
            "models_done": job.models_done,
            "error": job.error,
        }


# Singleton store
_store = JobStore()


def get_store() -> JobStore:
    return _store


def run_sync_job(
    job_id: str,
    odoo_url: str,
    odoo_db: str,
    odoo_username: str,
    odoo_api_key: str,
    target_database_url: str,
    batch_size: int,
    models: Optional[list[str]],
) -> None:
    """Run the ETL sync in a background thread.

    This function is meant to be called via ``threading.Thread``.
    It imports pipeline modules lazily so the web app starts fast.
    """
    store = get_store()
    store.update(job_id, state="running")

    try:
        from sqlalchemy import create_engine

        from odoo_etl.client import OdooClient
        from odoo_etl.config import Config
        from odoo_etl.ddl import ensure_sync_state_table
        from odoo_etl.pipeline import run_model_sync

        config = Config(
            odoo_url=odoo_url,
            odoo_db=odoo_db,
            odoo_username=odoo_username,
            odoo_api_key=odoo_api_key,
            target_database_url=target_database_url,
            batch_size=batch_size,
            models=models,
        )

        engine = create_engine(config.target_database_url)
        try:
            ensure_sync_state_table(engine)

            with OdooClient.from_config(config) as client:
                model_list: list[str] = []
                if config.models is not None:
                    model_list = config.models
                else:
                    from odoo_etl.schema import list_persistent_models
                    model_list = list_persistent_models(client)

                store.update(job_id, models_total=len(model_list))

                for model_name in model_list:
                    store.update(job_id, current_model=model_name)
                    result = run_model_sync(
                        client, engine, model_name, batch_size=config.batch_size
                    )
                    job = store.get(job_id)
                    if job is not None:
                        with store._lock:
                            job.results.append(
                                {
                                    "model_name": result.model_name,
                                    "records_processed": result.records_processed,
                                    "status": result.status,
                                    "error": sanitize_error(result.error) if result.error else None,
                                }
                            )
                            job.models_done = len(job.results)

            store.update(job_id, state="completed", current_model=None)
        finally:
            engine.dispose()

    except Exception as exc:
        logger.exception(
            "Job %s failed: %s", job_id, sanitize_error(exc)
        )
        store.update(job_id, state="failed", error=sanitize_error(exc))


def start_job(
    odoo_url: str,
    odoo_db: str,
    odoo_username: str,
    odoo_api_key: str,
    target_database_url: str,
    batch_size: int,
    models: Optional[list[str]],
) -> str:
    """Create a new job and start it in a background thread. Returns job_id."""
    store = get_store()
    job = store.create()

    t = threading.Thread(
        target=run_sync_job,
        args=(
            job.job_id,
            odoo_url,
            odoo_db,
            odoo_username,
            odoo_api_key,
            target_database_url,
            batch_size,
            models,
        ),
        daemon=True,
    )
    t.start()
    return job.job_id
