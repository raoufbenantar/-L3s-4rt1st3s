"""Configuration management for odoo-etl.

All settings loaded from environment variables to keep secrets out of code.
"""

from __future__ import annotations

import os
from dataclasses import dataclass, field
from typing import Optional


@dataclass(frozen=True)
class Config:
    """Immutable configuration for Odoo ETL connections.

    Attributes
    ----------
        odoo_url: Root URL of the Odoo instance (scheme + host[:port]).
        odoo_db: Database name on the Odoo instance.
        odoo_username: Login username.
        odoo_api_key: API key or password for the Odoo user.
        target_database_url: SQLAlchemy connection URI for the target database.
        batch_size: Number of records to fetch per RPC call.
        models: Optional subset of model technical names to sync.
            If ``None``, all non-transient models are considered.
    """

    odoo_url: str
    odoo_db: str
    odoo_username: str
    odoo_api_key: str = field(repr=False)
    target_database_url: str = field(repr=False)
    batch_size: int = 1000
    models: Optional[list[str]] = field(default=None)

    @classmethod
    def from_env(cls) -> "Config":
        """Build a :class:`Config` from environment variables.

        Required
        --------
        ``ODOO_URL``, ``ODOO_DB``, ``ODOO_USER``, ``ODOO_API_KEY``
        ``TARGET_DB_URI`` (or ``DATABASE_URL`` as fallback)

        Optional
        --------
        ``ETL_BATCH_SIZE`` (default 1000)
        ``ETL_MODELS`` (comma-separated model names)
        """
        odoo_url = os.environ.get("ODOO_URL", "").rstrip("/")
        odoo_db = os.environ.get("ODOO_DB", "")
        odoo_username = os.environ.get("ODOO_USER", "")
        odoo_api_key = os.environ.get("ODOO_API_KEY", "")
        target_database_url = os.environ.get("TARGET_DB_URI") or os.environ.get("DATABASE_URL", "")

        missing: list[str] = []
        if not odoo_url:
            missing.append("ODOO_URL")
        if not odoo_db:
            missing.append("ODOO_DB")
        if not odoo_username:
            missing.append("ODOO_USER")
        if not odoo_api_key:
            missing.append("ODOO_API_KEY")
        if not target_database_url:
            missing.append("TARGET_DB_URI (or DATABASE_URL)")

        if missing:
            raise ValueError(
                "Missing required environment variable(s): " + ", ".join(missing)
            )

        batch_size_str = os.environ.get("ETL_BATCH_SIZE")
        batch_size = 1000
        if batch_size_str:
            try:
                batch_size = int(batch_size_str)
            except ValueError:
                raise ValueError(
                    f"ETL_BATCH_SIZE must be an integer, got {batch_size_str!r}"
                )
        if batch_size <= 0:
            raise ValueError(
                f"ETL_BATCH_SIZE must be positive, got {batch_size}"
            )

        models: Optional[list[str]] = None
        models_str = os.environ.get("ETL_MODELS")
        if models_str:
            models = [m.strip() for m in models_str.split(",") if m.strip()]

        return cls(
            odoo_url=odoo_url,
            odoo_db=odoo_db,
            odoo_username=odoo_username,
            odoo_api_key=odoo_api_key,
            target_database_url=target_database_url,
            batch_size=batch_size,
            models=models,
        )
