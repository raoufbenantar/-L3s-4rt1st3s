//! `matchpay-platform`: pillar 2 "Plateforme" of the MatchPay backend.
//!
//! * [`ledger`] MPA-1 money ledger and its invariants I1-I6 (port of `bank_match/ledger.py`)
//! * [`store`]  SQLite star schema, lineage and append-only audit log (port of `organize/store.py`)
//! * [`audit`]  audit and lineage row types

pub mod audit;
pub mod error;
pub mod ledger;
pub mod store;

pub use audit::{AuditEntry, LineageRow};
pub use error::{PlatformError, Result};
pub use ledger::{reconcile, InvoiceMoney, Ledger, LineMoney, Totals};
pub use store::Store;
