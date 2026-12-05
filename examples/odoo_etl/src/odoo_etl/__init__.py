"""odoo-etl: Automated Zero-Touch Odoo ETL Engine."""

from odoo_etl.client import OdooClient
from odoo_etl.config import Config
from odoo_etl.errors import OdooETLError, OdooConnectionError, OdooAuthError, OdooAccessError
from odoo_etl.pipeline import SyncResult, run_model_sync, run_pipeline
from odoo_etl.schema import (
    FieldMeta,
    ModelSchema,
    discover_model_schema,
    list_persistent_models,
    table_name_for_model,
)
from odoo_etl.types import (
    BINARY_TYPES,
    RELATIONAL_TYPES,
    TYPE_MAP,
    odoo_type_to_sql_ddl,
)

__version__ = "0.1.0"

__all__: list[str] = [
    "Config",
    "OdooClient",
    "TYPE_MAP",
    "RELATIONAL_TYPES",
    "BINARY_TYPES",
    "odoo_type_to_sql_ddl",
    "FieldMeta",
    "ModelSchema",
    "discover_model_schema",
    "list_persistent_models",
    "table_name_for_model",
    "SyncResult",
    "run_model_sync",
    "run_pipeline",
    "OdooETLError",
    "OdooConnectionError",
    "OdooAuthError",
    "OdooAccessError",
]
