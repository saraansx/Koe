use std::{sync::Arc, time::Duration};

use moka::future::Cache;

use super::catalog::Catalog;
use crate::{
    errors::{AppError, AppResult},
    models::Lyrics,
    providers::LyricsProvider,
};

pub struct LyricsService {
    catalog: Arc<Catalog>,
    providers: Vec<Arc<dyn LyricsProvider>>,
    /// `None` records that no provider had lyrics for the track.
    cache: Cache<String, Option<Arc<Lyrics>>>,
}

impl LyricsService {
    pub fn new(
        catalog: Arc<Catalog>,
        providers: Vec<Arc<dyn LyricsProvider>>,
        ttl: Duration,
    ) -> Self {
        let cache = Cache::builder()
            .max_capacity(1_000)
            .time_to_live(ttl)
            .build();
        Self {
            catalog,
            providers,
            cache,
        }
    }

    /// Asks each provider in turn and stops at the first synced lyrics; plain
    /// lyrics are kept as the fallback.
    pub async fn lyrics(&self, track_id: &str) -> AppResult<Arc<Lyrics>> {
        let found = self
            .cache
            .try_get_with(track_id.to_string(), self.lookup(track_id))
            .await
            .map_err(|error: Arc<AppError>| (*error).clone())?;
        found.ok_or(AppError::NotFound("Lyrics"))
    }

    async fn lookup(&self, track_id: &str) -> AppResult<Option<Arc<Lyrics>>> {
        let track = self.catalog.track(track_id).await?;
        let mut plain = None;
        let mut failure = None;
        for provider in &self.providers {
            match provider.lyrics(&track).await {
                Ok(Some(lyrics)) if lyrics.synced => return Ok(Some(Arc::new(lyrics))),
                Ok(Some(lyrics)) => {
                    plain.get_or_insert(lyrics);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::info!(provider = provider.name(), %error, "lyrics lookup failed");
                    failure = Some(error);
                }
            }
        }
        match (plain, failure) {
            (Some(lyrics), _) => Ok(Some(Arc::new(lyrics))),
            // An outage is not "no lyrics": fail, so the answer is not cached.
            (None, Some(error)) => Err(error),
            (None, None) => Ok(None),
        }
    }
}
