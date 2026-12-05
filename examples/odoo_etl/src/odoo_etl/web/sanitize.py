"""Shared sanitization utilities for the web console.

Provides safe-error rendering so secrets (passwords, API keys) are never
leaked in user-visible messages or log output.
"""

from __future__ import annotations

import re

# ---------------------------------------------------------------------------
# Public sanitizers
# ---------------------------------------------------------------------------


def sanitize_error(exc: Exception | str, *, context: str = "") -> str:
    """Return a user-safe error string — never leaks secrets.

    Strips URI passwords and ``api_key`` / ``password`` / ``secret``
    patterns from *exc*'s message.  Accepts both exceptions and raw
    strings.

    Args:
        exc: The exception or string to sanitise.
        context: Optional prefix label (e.g. ``"DDL sync failed"``).

    Returns:
        Sanitised message string safe for display in the UI or logs.
    """
    msg = str(exc) if not isinstance(exc, str) else exc
    msg = _redact_uri_password(msg)
    msg = _redact_credential_patterns(msg)
    if context:
        return f"{context}: {msg}"
    return msg


def mask_db_uri(uri: str) -> str:
    """Mask the password portion of a SQLAlchemy database URI.

    Example::

        >>> mask_db_uri("postgresql://user:secret@host/db")
        "postgresql://user:****@host/db"

    Args:
        uri: Raw database URI.

    Returns:
        URI with password replaced by ``"****"``.
    """
    return _redact_uri_password(uri)


# ---------------------------------------------------------------------------
# Private helpers
# ---------------------------------------------------------------------------


def _redact_uri_password(text: str) -> str:
    """Replace ``://user:password@`` with ``://user:****@``."""
    return re.sub(r"(://[^:]+:)[^@]+(@)", r"\1****\2", text)


def _redact_credential_patterns(text: str) -> str:
    """Replace ``api_key=secret``, ``password=secret`` etc."""
    return re.sub(
        r"((?:api[_ ]?key|password|secret)\s*[:=]\s*)\S+",
        r"\1****",
        text,
        flags=re.IGNORECASE,
    )
