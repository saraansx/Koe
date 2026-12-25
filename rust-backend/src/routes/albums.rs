use axum::{extract::State, routing::get, Json, Router};

use super::extract::Path;
use crate::{errors::AppResult, models::Album, AppState};

pub fn routes() -> Router<AppState> {
    Router::new().route("/albums/{id}", get(album))
}

async fn album(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Album>> {
    let album = state.catalog.album(super::browse_id(&id, "album")?).await?;
    Ok(Json((*album).clone()))
}
