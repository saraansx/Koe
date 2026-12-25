use axum::{extract::State, routing::get, Json, Router};

use super::extract::Path;
use crate::{errors::AppResult, models::Lyrics, AppState};

pub fn routes() -> Router<AppState> {
    Router::new().route("/lyrics/{id}", get(lyrics))
}

/// 404 with code `not_found` when no source has lyrics for the track.
async fn lyrics(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Lyrics>> {
    let lyrics = state.lyrics.lyrics(super::track_id(&id)?).await?;
    Ok(Json((*lyrics).clone()))
}
