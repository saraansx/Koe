use axum::{extract::State, http::HeaderMap, response::Response, routing::get, Json, Router};
use serde::Deserialize;

use super::extract::{Path, Query};
use crate::{
    errors::AppResult,
    models::{Container, Quality, StreamInfo, Track},
    AppState,
};

#[derive(Deserialize)]
struct StreamParams {
    #[serde(default)]
    quality: Quality,
    #[serde(default)]
    container: Container,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/tracks/{id}", get(track))
        .route("/tracks/{id}/stream", get(stream))
        .route("/tracks/{id}/audio", get(audio))
}

async fn track(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Track>> {
    let track = state.catalog.track(super::track_id(&id)?).await?;
    Ok(Json((*track).clone()))
}

/// Resolves the track's audio. 200 means a playable stream exists right now.
async fn stream(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<StreamParams>,
) -> AppResult<Json<StreamInfo>> {
    let id = super::track_id(&id)?;
    Ok(Json(
        state
            .streaming
            .info(id, params.quality, params.container)
            .await?,
    ))
}

/// The audio itself, for an `<audio>` element. Supports range requests.
async fn audio(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(params): Query<StreamParams>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let id = super::track_id(&id)?;
    state
        .streaming
        .relay(id, params.quality, params.container, &headers)
        .await
}
