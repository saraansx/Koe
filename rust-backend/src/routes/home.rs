use axum::{extract::State, routing::get, Json, Router};
use serde_json::{json, Value};

use crate::{errors::AppResult, AppState};

pub fn routes() -> Router<AppState> {
    Router::new().route("/home", get(home))
}

/// The source's anonymous home feed: shelves of playlists, albums and songs.
async fn home(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let shelves = state.catalog.home().await?;
    Ok(Json(json!({ "shelves": *shelves })))
}
