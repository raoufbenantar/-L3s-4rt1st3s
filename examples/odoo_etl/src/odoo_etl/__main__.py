"""CLI entry point for odoo-etl.

Usage::

    python -m odoo_etl [--models a,b,c]

    # Or, after install:
    odoo-etl [--models a,b,c]

All connection details are read from environment variables
(see :class:`odoo_etl.config.Config`).
"""

from __future__ import annotations

import argparse
import dataclasses
import logging
import sys

from odoo_etl.config import Config
from odoo_etl.pipeline import run_pipeline

logger = logging.getLogger(__name__)


def _parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="odoo-etl",
        description="Zero-touch Odoo to SQL ETL engine.",
    )
    parser.add_argument(
        "--models",
        type=str,
        default=None,
        help="Comma-separated list of model technical names to sync "
        "(overrides ETL_MODELS env var / auto-discovery).",
    )
    parser.add_argument(
        "--verbose",
        "-v",
        action="store_true",
        default=False,
        help="Enable debug logging.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    """Run the ETL pipeline.

    Args:
        argv: CLI argument list (defaults to ``sys.argv[1:]``).

    Returns:
        Exit code (0 = all models succeeded, 1 = any failure).
    """
    args = _parse_args(argv)

    level = logging.DEBUG if args.verbose else logging.INFO
    logging.basicConfig(
        level=level,
        format="%(asctime)s [%(levelname)s] %(name)s: %(message)s",
        datefmt="%Y-%m-%dT%H:%M:%S",
    )

    config = Config.from_env()

    if args.models:
        # CLI --models overrides both config.models and auto-discovery
        config = dataclasses.replace(
            config,
            models=[m.strip() for m in args.models.split(",") if m.strip()],
        )

    try:
        results = run_pipeline(config)
    except Exception as exc:
        logger.critical("Pipeline failed: %s", exc)
        return 1

    # Report results
    errors = 0
    for result in results:
        if result.status == "error":
            logger.error("FAIL %s: %s", result.model_name, result.error)
            errors += 1
        elif result.status == "skipped":
            logger.warning("SKIP %s: %s", result.model_name, result.error or "unknown")
        else:
            logger.info("OK   %s: %d records", result.model_name, result.records_processed)

    return 1 if errors > 0 else 0


if __name__ == "__main__":
    sys.exit(main())
