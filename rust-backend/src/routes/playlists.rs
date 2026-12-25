use axum::{extract::State, routing::get, Json, Router};
use serde::Deserialize;
use serde_json::Value;

use super::extract::{Path, Query};
use crate::{errors::AppResult, AppState};

#[derive(Deserialize)]
struct Params {
    cursor: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/playlists/{id}", get(playlist))
}

/// Without a cursor: the playlist and its first tracks. With one: the next
/// page of tracks, in playlist order.
async fn playlist(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<Params>,
) -> AppResult<Json<Value>> {
    let id = super::browse_id(&id, "playlist")?;
    let body = match super::cursor(params.cursor.as_deref())? {
        Some(cursor) => serde_json::to_value(&*state.catalog.playlist_page(cursor).await?),
        None => serde_json::to_value(&*state.catalog.playlist(id).await?),
    };
    Ok(Json(body.expect("models serialize")))
}
