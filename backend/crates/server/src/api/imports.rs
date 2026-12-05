//! Demo and multipart dataset import endpoints.

use std::sync::Arc;

use axum::extract::{Multipart, Path as AxumPath, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use matchpay_collect::csv_loader::{
    load_customers, load_customers_bytes, load_invoices, load_invoices_bytes, load_statement,
    load_statement_bytes,
};
use matchpay_collect::excel::{xlsx_to_csv_bytes, Source as ExcelSource};
use serde_json::{json, Value};

use super::nonempty;
use crate::error::{ApiError, ApiResult, ServerError};
use crate::views::status;
use crate::workspace::AppState;

const DEMO_SETS: [(&str, &str); 3] = [
    ("demo", "Grossiste démo, export CSV standard"),
    (
        "demo2",
        "Second grossiste, export point-virgule, Windows-1256",
    ),
    ("vps", "Test live VPS (5 canaux, cp1256 + XLSX, 10 lignes)"),
];

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/datasets", get(datasets))
        .route("/import/demo/:name", post(import_demo))
        .route("/import", post(import_files))
}

async fn datasets(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!(DEMO_SETS
        .iter()
        .map(|(id, title)| {
            let available = if *id == "vps" {
                state
                    .root
                    .join("data/vps-inbox/Banque/releve_decembre_compte001.csv")
                    .exists()
            } else {
                state
                    .root
                    .join("data")
                    .join(id)
                    .join("statement.csv")
                    .exists()
            };
            json!({
                "id": id,
                "title": title,
                "available": available,
            })
        })
        .collect::<Vec<_>>()))
}

async fn import_demo(
    State(state): State<Arc<AppState>>,
    AxumPath(name): AxumPath<String>,
) -> ApiResult<Json<Value>> {
    if !DEMO_SETS.iter().any(|(id, _)| *id == name) {
        return Err(ServerError::NotFound("unknown demo dataset".into()).into());
    }
    let (customers, invoices, statement, source) = if name == "vps" {
        let dir = state.root.join("data/vps-inbox");
        let xlsx_path = dir.join("Drive/Suivi encaissements (2).xlsx");
        let csv_bytes = xlsx_to_csv_bytes(ExcelSource::Path(&xlsx_path))?;
        let customers = load_customers_bytes(&csv_bytes)?;
        let invoices = load_invoices(&dir.join("Compta/factures_ouvertes.csv"))?;
        let statement = load_statement(&dir.join("Banque/releve_decembre_compte001.csv"), None)?;
        (
            customers,
            invoices,
            statement,
            "vps/releve_decembre_compte001.csv (SYNTHETIC)".to_string(),
        )
    } else {
        let directory = state.root.join("data").join(&name);
        let customers = load_customers(&directory.join("customers.csv"))?;
        let invoices = load_invoices(&directory.join("invoices.csv"))?;
        let statement = load_statement(&directory.join("statement.csv"), None)?;
        (
            customers,
            invoices,
            statement,
            format!("{name}/statement.csv (SYNTHETIC)"),
        )
    };
    let mut workspace = state.workspace();
    workspace.load(customers, invoices, statement, &source)?;
    Ok(Json(status(&workspace)))
}

async fn import_files(
    State(state): State<Arc<AppState>>,
    multipart: Multipart,
) -> ApiResult<Json<Value>> {
    let upload = read_multipart(multipart).await?;
    let statement = load_statement_bytes(
        &upload.statement.bytes,
        nonempty(&upload.profile),
        &upload.statement.filename,
    )?;
    let invoices = load_invoices_bytes(&upload.invoices.bytes)?;
    let customers = load_customers_bytes(&upload.customers.bytes)?;
    let mut workspace = state.workspace();
    workspace.load(customers, invoices, statement, &upload.statement.filename)?;
    Ok(Json(status(&workspace)))
}

struct UploadedFile {
    filename: String,
    bytes: Vec<u8>,
}

struct ImportUpload {
    statement: UploadedFile,
    invoices: UploadedFile,
    customers: UploadedFile,
    profile: String,
}

async fn read_multipart(mut multipart: Multipart) -> ApiResult<ImportUpload> {
    let mut statement = None;
    let mut invoices = None;
    let mut customers = None;
    let mut profile = String::new();
    while let Some(field) = multipart.next_field().await.map_err(multipart_error)? {
        let name = field.name().unwrap_or("").to_string();
        if name == "profile" {
            profile = field.text().await.map_err(multipart_error)?;
            continue;
        }
        if !["statement", "invoices", "customers"].contains(&name.as_str()) {
            continue;
        }
        let fallback = if name == "statement" {
            "statement.csv"
        } else {
            "upload.csv"
        };
        let file = UploadedFile {
            filename: field.file_name().unwrap_or(fallback).to_string(),
            bytes: field.bytes().await.map_err(multipart_error)?.to_vec(),
        };
        match name.as_str() {
            "statement" => statement = Some(file),
            "invoices" => invoices = Some(file),
            "customers" => customers = Some(file),
            _ => unreachable!("field names were checked above"),
        }
    }
    Ok(ImportUpload {
        statement: statement.ok_or_else(|| missing_field("statement"))?,
        invoices: invoices.ok_or_else(|| missing_field("invoices"))?,
        customers: customers.ok_or_else(|| missing_field("customers"))?,
        profile,
    })
}

fn multipart_error(error: axum::extract::multipart::MultipartError) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, error.to_string())
}

fn missing_field(name: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("missing multipart field '{name}'"),
    )
}
