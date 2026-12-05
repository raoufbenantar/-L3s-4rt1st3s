"""Low-level Odoo XML-RPC client.

Pure stdlib implementation — no third-party Odoo libraries required.
"""

from __future__ import annotations

import logging
from types import TracebackType
from typing import Any, Optional
from xmlrpc.client import SafeTransport, ServerProxy, Transport

from odoo_etl.config import Config
from odoo_etl.errors import OdooAccessError, OdooAuthError, OdooConnectionError

logger = logging.getLogger(__name__)


class _TimeoutTransportMixin:
    """Mixin that applies a socket-level timeout to an XML-RPC transport."""

    def __init__(self, *args: Any, timeout: float = 60.0, **kwargs: Any) -> None:
        self._timeout = timeout
        super().__init__(*args, **kwargs)  # type: ignore[call-arg]

    def make_connection(self, *args: Any, **kwargs: Any) -> Any:
        conn = super().make_connection(*args, **kwargs)  # type: ignore[misc]
        if hasattr(conn, "timeout"):
            conn.timeout = self._timeout
        return conn


class _TimeoutTransport(_TimeoutTransportMixin, Transport):
    """HTTP XML-RPC transport with configurable timeout."""


class _TimeoutSafeTransport(_TimeoutTransportMixin, SafeTransport):
    """HTTPS XML-RPC transport with configurable timeout."""


def _make_transport(url: str, timeout: float) -> Transport | SafeTransport:
    """Return a timeout-enabled transport matching the URL scheme.

    Args:
        url: Full endpoint URL (used only to detect https/http).
        timeout: Socket-level timeout in seconds.

    Returns:
        A Transport (http) or SafeTransport (https) instance.
    """
    if url.startswith("https"):
        return _TimeoutSafeTransport(timeout=timeout)
    return _TimeoutTransport(timeout=timeout)


class OdooClient:
    """XML-RPC client for Odoo's external API.

    Usage::

        with OdooClient(url, db, user, key) as client:
            models = client.fields_get("res.partner", attributes=["type", "store"])
    """

    def __init__(
        self,
        url: str,
        db: str,
        username: str,
        api_key: str,
        timeout: float = 60.0,
    ) -> None:
        """Initialise client.

        Args:
            url: Root Odoo URL (e.g. ``https://my.odoo.com``).
            db: Odoo database name.
            username: Login username / e-mail.
            api_key: API key or password.
            timeout: Socket-level timeout in seconds (default 60.0).
        """
        self._url = url.rstrip("/")
        self._db = db
        self._username = username
        self._api_key = api_key
        self._timeout = timeout
        self._uid: Optional[int] = None
        self._common_proxy: Optional[ServerProxy] = None
        self._object_proxy: Optional[ServerProxy] = None

    # ------------------------------------------------------------------
    # Alternative constructors
    # ------------------------------------------------------------------

    @classmethod
    def from_config(cls, config: Config) -> OdooClient:
        """Create a client from a :class:`Config` instance.

        Args:
            config: ETL configuration.

        Returns:
            A new :class:`OdooClient` ready for authentication.
        """
        return cls(
            url=config.odoo_url,
            db=config.odoo_db,
            username=config.odoo_username,
            api_key=config.odoo_api_key,
        )

    # ------------------------------------------------------------------
    # Properties
    # ------------------------------------------------------------------

    @property
    def uid(self) -> int:
        """Authenticated user ID (raises :exc:`RuntimeError` if not authenticated)."""
        if self._uid is None:
            raise RuntimeError(
                "OdooClient not authenticated; call authenticate() or use as context manager."
            )
        return self._uid

    @property
    def common(self) -> ServerProxy:
        """Proxy for the ``/xmlrpc/2/common`` endpoint."""
        if self._common_proxy is None:
            transport = _make_transport(self._url, self._timeout)
            self._common_proxy = ServerProxy(
                f"{self._url}/xmlrpc/2/common",
                transport=transport,
                allow_none=True,
            )
        return self._common_proxy

    @property
    def object(self) -> ServerProxy:
        """Proxy for the ``/xmlrpc/2/object`` endpoint."""
        if self._object_proxy is None:
            transport = _make_transport(self._url, self._timeout)
            self._object_proxy = ServerProxy(
                f"{self._url}/xmlrpc/2/object",
                transport=transport,
                allow_none=True,
            )
        return self._object_proxy

    # ------------------------------------------------------------------
    # Authentication
    # ------------------------------------------------------------------

    def authenticate(self) -> int:
        """Authenticate against the Odoo instance.

        Returns:
            The user ID (``uid``).

        Raises:
            OdooConnectionError: If the server is unreachable.
            OdooAuthError: If authentication fails.
        """
        logger.info("Authenticating %s on %s db=%s", self._username, self._url, self._db)
        try:
            result = self.common.authenticate(
                self._db, self._username, self._api_key, {}
            )
        except Exception as exc:
            raise OdooConnectionError(
                f"Unable to reach Odoo at {self._url}/xmlrpc/2/common: {exc}"
            ) from exc

        if not isinstance(result, int):
            raise OdooAuthError(
                f"Authentication failed for user {self._username!r} "
                f"on database {self._db!r} at {self._url} — "
                f"unexpected response type {type(result).__name__}: {result!r}"
            )

        if result is False:  # type: ignore[comparison-overlap]
            raise OdooAuthError(
                f"Authentication failed for user {self._username!r} "
                f"on database {self._db!r} at {self._url} — "
                f"check credentials and API key permissions."
            )

        self._uid = result
        logger.info("Authenticated as uid=%d", self._uid)
        return self._uid

    # ------------------------------------------------------------------
    # Version
    # ------------------------------------------------------------------

    def version(self) -> dict[str, Any]:
        """Return Odoo server version information.

        Calls ``common.version()``.

        Returns:
            Dict with version info (e.g. ``{"server_version": "17.0", ...}``).
        """
        return self.common.version()

    # ------------------------------------------------------------------
    # Core RPC helper
    # ------------------------------------------------------------------

    def execute_kw(
        self,
        model: str,
        method: str,
        args: Optional[list[Any]] = None,
        kwargs: Optional[dict[str, Any]] = None,
    ) -> Any:
        """Call ``execute_kw`` on the Odoo object endpoint.

        Args:
            model: Technical model name (e.g. ``res.partner``).
            method: RPC method (e.g. ``search_read``, ``fields_get``).
            args: Positional arguments passed to the method.
            kwargs: Keyword arguments passed to the method.

        Returns:
            Raw RPC result (list, dict, int, …).

        Raises:
            RuntimeError: If not authenticated.
            OdooConnectionError: On RPC failure.
            OdooAccessError: On permission/access errors from the server.
        """
        if self._uid is None:
            raise RuntimeError(
                "OdooClient not authenticated; call authenticate() first."
            )
        payload: list[Any] = [args or []]
        if kwargs:
            payload.append(kwargs)

        try:
            return self.object.execute_kw(self._db, self._uid, self._api_key, model, method, *payload)
        except Exception as exc:
            msg = f"RPC call failed: {model}.{method}({args}, {kwargs}): {exc}"
            exc_str = str(exc)
            # Heuristic: Odoo access errors often mention "AccessError" or "access" in the fault string
            if "AccessError" in exc_str or "access" in exc_str.lower():
                raise OdooAccessError(msg) from exc
            raise OdooConnectionError(msg) from exc

    # ------------------------------------------------------------------
    # Convenience methods
    # ------------------------------------------------------------------

    def fields_get(
        self,
        model: str,
        attributes: Optional[list[str]] = None,
    ) -> dict[str, dict[str, Any]]:
        """Retrieve field definitions for *model*.

        Args:
            model: Technical model name.
            attributes: Subset of field attributes to return
                (e.g. ``["type", "store", "relation", "string"]``).
                ``None`` returns all attributes.

        Returns:
            Mapping of field name → attribute dict.
        """
        kw: dict[str, Any] = {}
        if attributes is not None:
            kw["attributes"] = attributes
        return self.execute_kw(model, "fields_get", kwargs=kw)

    def search_read(
        self,
        model: str,
        domain: list[Any],
        fields: Optional[list[str]] = None,
        offset: int = 0,
        limit: Optional[int] = None,
        order: Optional[str] = None,
    ) -> list[dict[str, Any]]:
        """Search and read records in one RPC call.

        Args:
            model: Technical model name.
            domain: Odoo search domain.
            fields: Subset of fields to return. ``None`` returns all.
            offset: Record offset for pagination.
            limit: Maximum records to return.
            order: ORDER BY clause (e.g. ``"id DESC"``).

        Returns:
            List of record dicts.
        """
        kwargs: dict[str, Any] = {
            "domain": domain,
            "fields": fields or [],
            "offset": offset,
        }
        if limit is not None:
            kwargs["limit"] = limit
        if order is not None:
            kwargs["order"] = order
        return self.execute_kw(model, "search_read", kwargs=kwargs)

    def search_count(self, model: str, domain: list[Any]) -> int:
        """Return the number of records matching *domain*.

        Args:
            model: Technical model name.
            domain: Odoo search domain.

        Returns:
            Record count.
        """
        return self.execute_kw(model, "search_count", kwargs={"domain": domain})

    # ------------------------------------------------------------------
    # Context manager
    # ------------------------------------------------------------------

    def __enter__(self) -> OdooClient:
        self.authenticate()
        return self

    def __exit__(
        self,
        exc_type: Optional[type[BaseException]],
        exc_val: Optional[BaseException],
        exc_tb: Optional[TracebackType],
    ) -> None:
        self._uid = None
        # Drop proxy references to close underlying connections
        self._common_proxy = None
        self._object_proxy = None
