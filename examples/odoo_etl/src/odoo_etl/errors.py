"""Exception hierarchy for odoo-etl.

Provides clear, distinguishable error types so callers can handle
connection failures, authentication rejections, and access-control
errors independently.
"""


class OdooETLError(Exception):
    """Base exception for all odoo-etl errors."""


class ConfigError(OdooETLError, ValueError):
    """Invalid or incomplete configuration."""


class OdooConnectionError(OdooETLError, ConnectionError):
    """Unable to reach the Odoo server or RPC endpoint."""


class OdooAuthError(OdooETLError, PermissionError):
    """Authentication rejected by the Odoo server."""


class OdooAccessError(OdooETLError, PermissionError):
    """Authenticated but lacking permission for the requested operation."""
