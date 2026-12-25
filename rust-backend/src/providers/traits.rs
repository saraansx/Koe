use async_trait::async_trait;
use serde::Deserialize;

use crate::{
    errors::AppResult,
    models::{Album, Artist, AudioFormat, Item, Lyrics, Page, Playlist, Shelf, Track},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchKind {
    #[default]
    All,
    Songs,
    Artists,
    Albums,
    Playlists,
}

/// Catalogue data. Cursors are opaque strings owned by the provider.
#[async_trait]
pub trait MusicProvider: Send + Sync {
    async fn search(
        &self,
        query: &str,
        kind: SearchKind,
        cursor: Option<&str>,
    ) -> AppResult<Page<Item>>;
    async fn track(&self, id: &str) -> AppResult<Track>;
    async fn artist(&self, id: &str) -> AppResult<Artist>;
    async fn album(&self, id: &str) -> AppResult<Album>;
    async fn playlist(&self, id: &str) -> AppResult<Playlist>;
    async fn playlist_page(&self, cursor: &str) -> AppResult<Page<Track>>;
    async fn home(&self) -> AppResult<Vec<Shelf>>;
}

#[async_trait]
pub trait StreamProvider: Send + Sync {
    /// Every audio rendition that is openly playable. Never empty.
    async fn audio_formats(&self, track_id: &str) -> AppResult<Vec<AudioFormat>>;
}

#[async_trait]
pub trait LyricsProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn lyrics(&self, track: &Track) -> AppResult<Option<Lyrics>>;
}
