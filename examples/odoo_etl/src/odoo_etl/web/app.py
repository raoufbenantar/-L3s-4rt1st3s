"""FastAPI application factory for the Odoo ETL web frontend."""

from __future__ import annotations

import logging
from pathlib import Path

from fastapi import FastAPI
from fastapi.staticfiles import StaticFiles

from odoo_etl.web.routes import router

logger = logging.getLogger(__name__)

_HERE = Path(__file__).resolve().parent


def create_app() -> FastAPI:
    """Build and return the FastAPI application.

    Docs endpoints are disabled to avoid leaking server details from the
    credential-entry console.  Sessions are not used (credentials live in
    server memory for the request lifetime only).
    """
    app = FastAPI(
        title="Odoo ETL Console",
        description="Zero-Touch Odoo ETL — connection console and sync runner.",
        version="0.1.0",
        docs_url=None,
        redoc_url=None,
        openapi_url=None,
    )

    # Static files
    static_dir = _HERE / "static"
    if static_dir.is_dir():
        app.mount("/static", StaticFiles(directory=str(static_dir)), name="static")

    # Routes
    app.include_router(router)

    return app
