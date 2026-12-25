use std::{hash::Hash, sync::Arc, time::Duration};

use moka::future::Cache;

use crate::{
    errors::{AppError, AppResult},
    models::{Album, Artist, Item, Page, Playlist, Shelf, Track},
    providers::{MusicProvider, SearchKind},
};

const CAPACITY: u64 = 2_000;

/// Cached catalogue lookups. Concurrent requests for one key share a single
/// upstream call; failures are not cached.
pub struct Catalog {
    provider: Arc<dyn MusicProvider>,
    search: Cache<(String, SearchKind, Option<String>), Arc<Page<Item>>>,
    tracks: Cache<String, Arc<Track>>,
    artists: Cache<String, Arc<Artist>>,
    albums: Cache<String, Arc<Album>>,
    playlists: Cache<String, Arc<Playlist>>,
    playlist_pages: Cache<String, Arc<Page<Track>>>,
    home: Cache<(), Arc<Vec<Shelf>>>,
}

fn cache<K, V>(ttl: Duration) -> Cache<K, V>
where
    K: Hash + Eq + Send + Sync + 'static,
    V: Clone + Send + Sync + 'static,
{
    Cache::builder()
        .max_capacity(CAPACITY)
        .time_to_live(ttl)
        .build()
}

async fn cached<K, V, F>(cache: &Cache<K, Arc<V>>, key: K, load: F) -> AppResult<Arc<V>>
where
    K: Hash + Eq + Send + Sync + 'static,
    V: Send + Sync + 'static,
    F: std::future::Future<Output = AppResult<V>>,
{
    cache
        .try_get_with(key, async { load.await.map(Arc::new) })
        .await
        .map_err(|error: Arc<AppError>| (*error).clone())
}

impl Catalog {
    pub fn new(provider: Arc<dyn MusicProvider>, ttl: Duration) -> Self {
        Self {
            provider,
            search: cache(ttl.min(Duration::from_secs(600))),
            tracks: cache(ttl),
            artists: cache(ttl),
            albums: cache(ttl),
            playlists: cache(ttl),
            playlist_pages: cache(ttl),
            home: cache(ttl.min(Duration::from_secs(900))),
        }
    }

    pub async fn search(
        &self,
        query: &str,
        kind: SearchKind,
        cursor: Option<&str>,
    ) -> AppResult<Arc<Page<Item>>> {
        let key = (query.to_string(), kind, cursor.map(String::from));
        cached(&self.search, key, self.provider.search(query, kind, cursor)).await
    }

    pub async fn track(&self, id: &str) -> AppResult<Arc<Track>> {
        cached(&self.tracks, id.into(), self.provider.track(id)).await
    }

    pub async fn artist(&self, id: &str) -> AppResult<Arc<Artist>> {
        cached(&self.artists, id.into(), self.provider.artist(id)).await
    }

    pub async fn album(&self, id: &str) -> AppResult<Arc<Album>> {
        cached(&self.albums, id.into(), self.provider.album(id)).await
    }

    pub async fn playlist(&self, id: &str) -> AppResult<Arc<Playlist>> {
        cached(&self.playlists, id.into(), self.provider.playlist(id)).await
    }

    pub async fn playlist_page(&self, cursor: &str) -> AppResult<Arc<Page<Track>>> {
        let load = self.provider.playlist_page(cursor);
        cached(&self.playlist_pages, cursor.into(), load).await
    }

    pub async fn home(&self) -> AppResult<Arc<Vec<Shelf>>> {
        cached(&self.home, (), self.provider.home()).await
    }
}
