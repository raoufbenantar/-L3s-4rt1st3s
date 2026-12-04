#![forbid(unsafe_code)]

//! `matchpay-collect`: pillar 1 "Moteur", the data-collection engine.
//!
//! * [`profile`]    bank statement profiles (`generic_csv`, `semicolon_fr`)
//! * [`csv_loader`] statement, invoice and customer loaders
//! * [`excel`]      read-only `.xlsx` access
//! * [`discovery`]  allowlisted folder scan, header classification, approved reads
//! * [`dataset`]    generated dataset directories (`eval/common.load_dataset`)
//! * [`connector`]  the connector mesh: one trait, files / logs / SQLite journals / Odoo / telemetry
//!
//! Everything here is read-only: files are parsed, never modified.

pub mod classify;
pub mod connector;
pub mod csv_loader;
pub mod dataset;
pub mod decode;
pub mod discovery;
pub mod error;
pub mod excel;
pub mod profile;
pub mod sources;

pub use classify::Kind;
pub use connector::{
    Connector, Cursor, HealthStatus, ProbeReport, RawRecordEnvelope, SchemaHint, TargetSpec,
};
pub use csv_loader::{
    load_customers, load_invoices, load_statement, load_statement_bytes, ImportResult,
};
pub use dataset::{load_dataset, Dataset, Truth};
pub use discovery::{Candidate, Discovery, Scan};
pub use error::{CollectError, Result};
pub use sources::{Allowlist, Sources, SwitchState};
