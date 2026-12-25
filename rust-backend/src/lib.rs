pub mod config;
pub mod database;
pub mod errors;
pub mod models;
pub mod providers;
pub mod routes;
pub mod services;

use std::sync::Arc;

use axum::Router;

use config::Config;
use database::Library;
use providers::{lrclib::Lrclib, youtube_music::YouTubeMusic, LyricsProvider};
use services::{catalog::Catalog, lyrics::LyricsService, streaming::Streaming};

#[derive(Clone)]
pub struct AppState {
    pub catalog: Arc<Catalog>,
    pub streaming: Arc<Streaming>,
    pub lyrics: Arc<LyricsService>,
    pub library: Library,
}

/// Wires the providers into the services. Swapping the music source means
/// changing the providers built here; routes and services only see traits.
pub async fn app(config: Config) -> Result<Router, Box<dyn std::error::Error>> {
    let library = Library::open(&config.database_url).await?;
    let youtube = Arc::new(YouTubeMusic::new(&config)?);
    let mut lyrics: Vec<Arc<dyn LyricsProvider>> = vec![youtube.clone()];
    if let Some(url) = &config.lrclib_url {
        lyrics.push(Arc::new(Lrclib::new(url.clone(), config.request_timeout)?));
    }

    let catalog = Arc::new(Catalog::new(youtube.clone(), config.cache_ttl));
    let state = AppState {
        streaming: Arc::new(Streaming::new(youtube, &config)?),
        lyrics: Arc::new(LyricsService::new(
            catalog.clone(),
            lyrics,
            config.cache_ttl,
        )),
        catalog,
        library,
    };
    routes::router(state, &config)
}
