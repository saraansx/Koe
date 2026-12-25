use axum::{extract::State, routing::get, Json, Router};

use super::extract::Path;
use crate::{errors::AppResult, models::Artist, AppState};

pub fn routes() -> Router<AppState> {
    Router::new().route("/artists/{id}", get(artist))
}

async fn artist(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Artist>> {
    let artist = state
        .catalog
        .artist(super::browse_id(&id, "artist")?)
        .await?;
    Ok(Json((*artist).clone()))
}
