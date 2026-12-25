mod albums;
mod artists;
mod extract;
mod home;
mod library;
mod lyrics;
mod playlists;
mod search;
mod tracks;

use std::{
    net::{IpAddr, SocketAddr},
    sync::{Arc, LazyLock},
    time::Duration,
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{header, HeaderValue, Method},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use regex::Regex;
use serde_json::json;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::{
    config::Config,
    errors::{AppError, AppResult},
    AppState,
};

pub fn router(state: AppState, config: &Config) -> Result<Router, Box<dyn std::error::Error>> {
    let origins = config
        .allowed_origins
        .iter()
        .map(|o| HeaderValue::from_str(o))
        .collect::<Result<Vec<_>, _>>()?;
    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([header::CONTENT_TYPE, header::RANGE])
        .expose_headers([
            header::CONTENT_RANGE,
            header::CONTENT_LENGTH,
            header::ACCEPT_RANGES,
        ])
        .max_age(Duration::from_secs(3600));

    let limiter: Arc<DefaultKeyedRateLimiter<IpAddr>> = Arc::new(RateLimiter::keyed(
        Quota::per_second(config.rate_limit_per_second).allow_burst(config.rate_limit_burst),
    ));

    let api = Router::new()
        .route("/health", get(health))
        .merge(search::routes())
        .merge(home::routes())
        .merge(tracks::routes())
        .merge(artists::routes())
        .merge(albums::routes())
        .merge(playlists::routes())
        .merge(lyrics::routes())
        .nest("/library", library::routes())
        .fallback(|| async { AppError::NotFound("Endpoint") });

    Ok(Router::new()
        .nest("/api", api)
        .fallback(|| async { AppError::NotFound("Endpoint") })
        .with_state(state)
        .layer(middleware::from_fn_with_state(limiter, rate_limit))
        .layer(cors)
        .layer(TraceLayer::new_for_http()))
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

async fn rate_limit(
    State(limiter): State<Arc<DefaultKeyedRateLimiter<IpAddr>>>,
    request: Request,
    next: Next,
) -> Response {
    let ip = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::from([0, 0, 0, 0]), |info| info.0.ip());
    match limiter.check_key(&ip) {
        Ok(()) => next.run(request).await,
        Err(not_until) => {
            let wait = not_until.wait_time_from(governor::clock::Clock::now(
                &governor::clock::DefaultClock::default(),
            ));
            AppError::RateLimited {
                retry_after_secs: wait.as_secs().max(1),
            }
            .into_response()
        }
    }
}

// ---------------------------------------------------------------- validation

/// YouTube video ids: 11 characters of the URL-safe base64 alphabet.
pub(crate) fn track_id(id: &str) -> AppResult<&str> {
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{11}$").unwrap());
    if ID.is_match(id) {
        Ok(id)
    } else {
        Err(AppError::BadRequest(
            "track id must be 11 letters, digits, - or _".into(),
        ))
    }
}

pub(crate) fn browse_id<'a>(id: &'a str, what: &str) -> AppResult<&'a str> {
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{2,128}$").unwrap());
    if ID.is_match(id) {
        Ok(id)
    } else {
        Err(AppError::BadRequest(format!("{what} id is not valid")))
    }
}

pub(crate) fn cursor(value: Option<&str>) -> AppResult<Option<&str>> {
    match value {
        None | Some("") => Ok(None),
        Some(c) if c.len() <= 4096 && c.bytes().all(|b| b.is_ascii_graphic()) => Ok(Some(c)),
        Some(_) => Err(AppError::BadRequest("cursor is not valid".into())),
    }
}
