use axum::{extract::State, routing::get, Json, Router};
use serde::Deserialize;

use super::extract::Query;
use crate::{
    errors::{AppError, AppResult},
    models::{Item, Page},
    providers::SearchKind,
    AppState,
};

#[derive(Deserialize)]
struct Params {
    q: Option<String>,
    #[serde(default, rename = "type")]
    kind: SearchKind,
    cursor: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/search", get(search))
}

async fn search(
    State(state): State<AppState>,
    Query(params): Query<Params>,
) -> AppResult<Json<Page<Item>>> {
    let query = params.q.as_deref().unwrap_or_default().trim();
    if query.is_empty() {
        return Err(AppError::BadRequest("q must not be empty".into()));
    }
    if query.chars().count() > 200 {
        return Err(AppError::BadRequest(
            "q is longer than 200 characters".into(),
        ));
    }
    let cursor = super::cursor(params.cursor.as_deref())?;
    let page = state.catalog.search(query, params.kind, cursor).await?;
    Ok(Json((*page).clone()))
}
