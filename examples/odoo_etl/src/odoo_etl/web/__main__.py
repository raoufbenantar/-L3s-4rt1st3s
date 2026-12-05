"""CLI entry-point for the Odoo ETL web console.

Usage:
    python -m odoo_etl.web [--host HOST] [--port PORT]
"""

from __future__ import annotations

import argparse
import logging
import sys


def main() -> None:
    parser = argparse.ArgumentParser(
        prog="odoo-etl-ui",
        description="Odoo ETL Web Console — connection console and sync runner.",
    )
    parser.add_argument(
        "--host",
        default="127.0.0.1",
        help="Bind address (default: 127.0.0.1 for local-only access)",
    )
    parser.add_argument(
        "--port",
        type=int,
        default=8420,
        help="Port number (default: 8420)",
    )
    parser.add_argument(
        "--reload",
        action="store_true",
        help="Enable auto-reload (development only)",
    )
    args = parser.parse_args()

    logging.basicConfig(
        level=logging.INFO,
        format="%(asctime)s  %(levelname)-8s  %(name)s  %(message)s",
        datefmt="%H:%M:%S",
    )

    try:
        import uvicorn
    except ImportError:
        print(
            "Error: uvicorn is not installed.\n"
            "Install web dependencies:  pip install 'fastapi>=0.110' 'uvicorn[standard]>=0.27' 'jinja2>=3.1' 'python-multipart>=0.0.9'",
            file=sys.stderr,
        )
        sys.exit(1)

    print(f"\n  Odoo ETL Console")
    print(f"  http://{args.host}:{args.port}\n")

    uvicorn.run(
        "odoo_etl.web.app:create_app",
        factory=True,
        host=args.host,
        port=args.port,
        reload=args.reload,
        log_level="info",
    )


if __name__ == "__main__":
    main()
