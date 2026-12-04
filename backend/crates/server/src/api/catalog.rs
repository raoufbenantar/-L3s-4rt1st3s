//! BI catalog: ingested sources, their canonical-table mappings and confidence, staged records,
//! cross-source identities, and admin remapping (an admin decision always wins).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use matchpay_ontology::concept;
use matchpay_platform::{MappingRow, PlatformRepository};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{ApiResult, ServerError};
use crate::workspace::AppState;

pub(super) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/catalog", get(catalog))
        .route("/catalog/:id", get(detail))
        .route("/catalog/:id/remap", post(remap))
        .route("/ontology", get(ontology))
}

async fn catalog(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    let sources = ws.store.sources()?;
    let counts = json!({
        "sources": sources.len(), "approved": sources.iter().filter(|s| s.approved).count(),
        "envelopes": ws.store.count("raw_record_envelopes")?, "events": ws.store.count("process_events")?,
        "crosswalk": ws.store.count("dim_entity_crosswalk")?, "cached_schemas": ws.store.count("schema_mapping_cache")?,
    });
    Ok(Json(json!({"sources": sources, "counts": counts})))
}

async fn detail(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let ws = state.workspace();
    let source = ws
        .store
        .source(&id)?
        .ok_or_else(|| ServerError::NotFound("unknown source".into()))?;
    let envelopes = ws.store.envelopes(&id, 20)?;
    Ok(Json(
        json!({"source": source, "envelopes": envelopes, "concept": concept(&source.source_class)}),
    ))
}

#[derive(Debug, Deserialize)]
struct RemapInput {
    source_class: String,
    #[serde(default)]
    field_map: Option<Value>,
    #[serde(default = "admin")]
    user: String,
}

fn admin() -> String {
    "admin".into()
}

async fn remap(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(input): Json<RemapInput>,
) -> ApiResult<Json<Value>> {
    let c = if input.source_class == "noise" {
        None
    } else {
        Some(concept(&input.source_class).ok_or_else(|| {
            ServerError::BadRequest(format!("unknown concept '{}'", input.source_class))
        })?)
    };
    let table = c.map(|c| c.canonical_table.to_string()).unwrap_or_default();
    let ws = state.workspace();
    let source = ws
        .store
        .source(&id)?
        .ok_or_else(|| ServerError::NotFound("unknown source".into()))?;
    let field_map = match input.field_map {
        Some(m) => m,
        None => {
            let cols: Vec<String> = source
                .detail
                .get("columns")
                .and_then(|c| serde_json::from_value(c.clone()).ok())
                .unwrap_or_default();
            matchpay_ontology::classify_columns(&cols)
                .into_iter()
                .find(|s| s.concept == input.source_class)
                .map(|s| json!(s.field_map))
                .unwrap_or_else(|| json!({}))
        }
    };
    ws.store
        .remap_source(&id, &input.source_class, &table, &field_map, "admin")?;
    if !source.schema_signature.is_empty() {
        ws.store.put_mapping(&MappingRow {
            schema_signature: source.schema_signature.clone(),
            target_table: table.clone(),
            concept: input.source_class.clone(),
            field_map: field_map.clone(),
            confidence: 1.0,
            decided_by: "admin".into(),
            created_at: String::new(),
        })?;
    }
    let routed = ws.store.route_envelopes(&id, "mapped", &table, 1.0)?;
    ws.store.audit(
        &input.user,
        "catalog:remap",
        &id,
        &json!({"from": source.source_class, "to": input.source_class, "envelopes": routed}),
    )?;
    Ok(Json(
        json!({"source": ws.store.source(&id)?, "envelopes_routed": routed}),
    ))
}

async fn ontology(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let rows = state.workspace().store.ontology_rows()?;
    let mut v = matchpay_ontology::to_json();
    v["stored_concepts"] = json!(rows);
    Ok(Json(v))
}
