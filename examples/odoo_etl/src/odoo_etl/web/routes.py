"""HTTP routes: page rendering and JSON API endpoints."""

from __future__ import annotations

import logging
import re
from typing import Optional

from fastapi import APIRouter, Form, Request
from fastapi.responses import HTMLResponse, JSONResponse
from fastapi.templating import Jinja2Templates
from pathlib import Path

from sqlalchemy import create_engine, text

from odoo_etl.client import OdooClient
from odoo_etl.config import Config
from odoo_etl.errors import OdooAuthError, OdooConnectionError
from odoo_etl.web.jobs import get_store, start_job
from odoo_etl.web.sanitize import sanitize_error

logger = logging.getLogger(__name__)

router = APIRouter()

_HERE = Path(__file__).resolve().parent
templates = Jinja2Templates(directory=str(_HERE / "templates"))


def _parse_models(raw: str) -> Optional[list[str]]:
    """Parse comma/newline-separated model list. Returns None if empty."""
    if not raw or not raw.strip():
        return None
    models = [m.strip() for m in re.split(r"[,\n]+", raw) if m.strip()]
    return models or None


# ---------------------------------------------------------------------------
# Pages
# ---------------------------------------------------------------------------

@router.get("/", response_class=HTMLResponse)
async def index_page(request: Request) -> HTMLResponse:
    return templates.TemplateResponse("index.html", {"request": request})


# ---------------------------------------------------------------------------
# API: Test Odoo connection
# ---------------------------------------------------------------------------

@router.post("/api/test-odoo")
async def test_odoo(
    request: Request,
    odoo_url: str = Form(""),
    odoo_db: str = Form(""),
    odoo_username: str = Form(""),
    odoo_api_key: str = Form(""),
) -> JSONResponse:
    odoo_url = odoo_url.strip().rstrip("/")
    odoo_db = odoo_db.strip()
    odoo_username = odoo_username.strip()

    missing = []
    if not odoo_url:
        missing.append("Odoo URL")
    if not odoo_db:
        missing.append("Database")
    if not odoo_username:
        missing.append("Username")
    if not odoo_api_key:
        missing.append("API Key")
    if missing:
        return JSONResponse(
            {"ok": False, "error": f"Missing: {', '.join(missing)}"}, status_code=400
        )

    try:
        config = Config(
            odoo_url=odoo_url,
            odoo_db=odoo_db,
            odoo_username=odoo_username,
            odoo_api_key=odoo_api_key,
            target_database_url="sqlite:///:memory:",  # dummy for test
        )
        client = OdooClient.from_config(config)
        client.authenticate()
        version_info = client.version()
        server_version = version_info.get("server_version", "unknown")
        return JSONResponse(
            {
                "ok": True,
                "message": f"Connected. Odoo {server_version}",
                "version": server_version,
            }
        )
    except OdooAuthError as exc:
        return JSONResponse(
            {"ok": False, "error": f"Authentication failed: {sanitize_error(exc)}"},
            status_code=401,
        )
    except OdooConnectionError as exc:
        return JSONResponse(
            {"ok": False, "error": f"Connection error: {sanitize_error(exc)}"},
            status_code=502,
        )
    except Exception as exc:
        logger.exception("Unexpected error testing Odoo connection")
        return JSONResponse(
            {"ok": False, "error": f"Unexpected: {sanitize_error(exc)}"},
            status_code=500,
        )


# ---------------------------------------------------------------------------
# API: Test target DB connection
# ---------------------------------------------------------------------------

@router.post("/api/test-db")
async def test_db(
    request: Request,
    target_database_url: str = Form(""),
) -> JSONResponse:
    target_database_url = target_database_url.strip()

    if not target_database_url:
        return JSONResponse(
            {"ok": False, "error": "Missing: Target Database URI"}, status_code=400
        )

    try:
        engine = create_engine(target_database_url)
        try:
            with engine.connect() as conn:
                conn.execute(text("SELECT 1"))
            # Try to detect database type
            url = engine.url
            db_type = url.get_backend_name() if hasattr(url, "get_backend_name") else str(url.drivername)
            return JSONResponse(
                {
                    "ok": True,
                    "message": f"Connected to {db_type} database",
                }
            )
        finally:
            engine.dispose()
    except Exception as exc:
        safe_msg = sanitize_error(exc)
        logger.exception("Error testing target database: %s", safe_msg)
        return JSONResponse(
            {"ok": False, "error": f"Database error: {safe_msg}"},
            status_code=502,
        )


# ---------------------------------------------------------------------------
# API: Start sync job
# ---------------------------------------------------------------------------

@router.post("/api/sync")
async def start_sync(
    request: Request,
    odoo_url: str = Form(""),
    odoo_db: str = Form(""),
    odoo_username: str = Form(""),
    odoo_api_key: str = Form(""),
    target_database_url: str = Form(""),
    batch_size: str = Form("1000"),
    models: str = Form(""),
) -> JSONResponse:
    odoo_url = odoo_url.strip().rstrip("/")
    odoo_db = odoo_db.strip()
    odoo_username = odoo_username.strip()
    target_database_url = target_database_url.strip()

    missing = []
    if not odoo_url:
        missing.append("Odoo URL")
    if not odoo_db:
        missing.append("Database")
    if not odoo_username:
        missing.append("Username")
    if not odoo_api_key:
        missing.append("API Key")
    if not target_database_url:
        missing.append("Target Database URI")
    if missing:
        return JSONResponse(
            {"ok": False, "error": f"Missing: {', '.join(missing)}"}, status_code=400
        )

    try:
        bs = int(batch_size)
        if bs <= 0:
            raise ValueError("must be positive")
        if bs > 100000:
            bs = 100000
    except ValueError:
        return JSONResponse(
            {"ok": False, "error": "Batch size must be a positive integer"},
            status_code=400,
        )

    model_list = _parse_models(models)

    job_id = start_job(
        odoo_url=odoo_url,
        odoo_db=odoo_db,
        odoo_username=odoo_username,
        odoo_api_key=odoo_api_key,
        target_database_url=target_database_url,
        batch_size=bs,
        models=model_list,
    )

    return JSONResponse({"ok": True, "job_id": job_id})


# ---------------------------------------------------------------------------
# API: Poll job status
# ---------------------------------------------------------------------------

@router.get("/api/status/{job_id}")
async def job_status(job_id: str) -> JSONResponse:
    store = get_store()
    job = store.get(job_id)
    if job is None:
        return JSONResponse({"ok": False, "error": "Job not found"}, status_code=404)
    return JSONResponse(store.to_dict(job))
