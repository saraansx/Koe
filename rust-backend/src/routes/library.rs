use axum::{
    extract::State,
    http::StatusCode,
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::extract::{Json as Body, Path, Query};
use crate::{
    database::{Favorite, Play},
    errors::{AppError, AppResult},
    models::{LocalPlaylist, LocalPlaylistSummary, Track},
    AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/favorites", get(favorites))
        .route(
            "/favorites/{id}",
            put(add_favorite).delete(remove_favorite).get(is_favorite),
        )
        .route(
            "/history",
            get(history).post(record_play).delete(clear_history),
        )
        .route("/recent", get(recent))
        .route("/playlists", get(playlists).post(create_playlist))
        .route(
            "/playlists/{id}",
            get(playlist).patch(rename_playlist).delete(delete_playlist),
        )
        .route("/playlists/{id}/tracks", post(add_to_playlist))
        .route(
            "/playlists/{id}/entries/{entry}",
            delete(remove_from_playlist),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrackRef {
    track_id: String,
}

#[derive(Deserialize)]
struct Limit {
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

/// Library rows store metadata from the catalogue, never from the request.
async fn resolve(state: &AppState, id: &str) -> AppResult<Track> {
    Ok((*state.catalog.track(super::track_id(id)?).await?).clone())
}

fn limit(params: Limit, default: u32) -> u32 {
    params.limit.unwrap_or(default).clamp(1, 500)
}

fn name(raw: &str) -> AppResult<&str> {
    let name = raw.trim();
    match name.chars().count() {
        0 => Err(AppError::BadRequest("name must not be empty".into())),
        1..=100 => Ok(name),
        _ => Err(AppError::BadRequest(
            "name is longer than 100 characters".into(),
        )),
    }
}

async fn favorites(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let items: Vec<Favorite> = state.library.favorites().await?;
    Ok(Json(json!({ "items": items })))
}

async fn is_favorite(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let favorite = state.library.is_favorite(super::track_id(&id)?).await?;
    Ok(Json(json!({ "favorite": favorite })))
}

async fn add_favorite(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let track = resolve(&state, &id).await?;
    state.library.add_favorite(&track).await?;
    Ok(Json(json!({ "favorite": true, "track": track })))
}

async fn remove_favorite(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    state.library.remove_favorite(super::track_id(&id)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn history(
    State(state): State<AppState>,
    Query(params): Query<Limit>,
) -> AppResult<Json<Value>> {
    let items: Vec<Play> = state.library.history(limit(params, 100)).await?;
    Ok(Json(json!({ "items": items })))
}

async fn recent(
    State(state): State<AppState>,
    Query(params): Query<Limit>,
) -> AppResult<Json<Value>> {
    let items: Vec<Play> = state.library.recent(limit(params, 20)).await?;
    Ok(Json(json!({ "items": items })))
}

async fn record_play(
    State(state): State<AppState>,
    Body(body): Body<TrackRef>,
) -> AppResult<StatusCode> {
    let track = resolve(&state, &body.track_id).await?;
    state.library.record_play(&track).await?;
    Ok(StatusCode::CREATED)
}

async fn clear_history(State(state): State<AppState>) -> AppResult<StatusCode> {
    state.library.clear_history().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn playlists(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let items: Vec<LocalPlaylistSummary> = state.library.playlists().await?;
    Ok(Json(json!({ "items": items })))
}

async fn create_playlist(
    State(state): State<AppState>,
    Body(body): Body<Name>,
) -> AppResult<(StatusCode, Json<LocalPlaylistSummary>)> {
    let created = state.library.create_playlist(name(&body.name)?).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn playlist(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<LocalPlaylist>> {
    Ok(Json(state.library.playlist(id).await?))
}

async fn rename_playlist(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Body(body): Body<Name>,
) -> AppResult<StatusCode> {
    state.library.rename_playlist(id, name(&body.name)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_playlist(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<StatusCode> {
    state.library.delete_playlist(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_to_playlist(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Body(body): Body<TrackRef>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let track = resolve(&state, &body.track_id).await?;
    let entry_id = state.library.add_to_playlist(id, &track).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "entryId": entry_id, "track": track })),
    ))
}

async fn remove_from_playlist(
    State(state): State<AppState>,
    Path((id, entry)): Path<(i64, i64)>,
) -> AppResult<StatusCode> {
    state.library.remove_from_playlist(id, entry).await?;
    Ok(StatusCode::NO_CONTENT)
}
