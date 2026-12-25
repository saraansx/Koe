//! YouTube Music through InnerTube, the JSON API behind the official clients.

mod client;
mod parse;
mod player;

use std::collections::HashSet;

use async_trait::async_trait;
use serde_json::json;

use self::client::{Client, InnerTube};
use super::{LyricsProvider, MusicProvider, SearchKind, StreamProvider};
use crate::{
    config::Config,
    errors::{AppError, AppResult},
    models::{Album, Artist, AudioFormat, Item, Lyrics, Page, Playlist, Shelf, Track},
};

/// Upper bound on pages fetched for one playlist (about 100 tracks each).
const MAX_PLAYLIST_PAGES: usize = 20;

pub struct YouTubeMusic {
    api: InnerTube,
}

impl YouTubeMusic {
    pub fn new(config: &Config) -> Result<Self, reqwest::Error> {
        Ok(Self {
            api: InnerTube::new(config)?,
        })
    }
}

/// Filter tokens the web client sends for its search chips.
fn search_params(kind: SearchKind) -> Option<&'static str> {
    match kind {
        SearchKind::All => None,
        SearchKind::Songs => Some("EgWKAQIIAWoSEAQQAxAFEAkQChAVEBAQDhAR"),
        SearchKind::Artists => Some("EgWKAQIgAWoSEAQQAxAFEAkQChAVEBAQDhAR"),
        SearchKind::Albums => Some("EgWKAQIYAWoSEAQQAxAFEAkQChAVEBAQDhAR"),
        SearchKind::Playlists => Some("EgeKAQQoAEABahIQBBADEAUQCRAKEBUQEBAOEBE%3D"),
    }
}

#[async_trait]
impl MusicProvider for YouTubeMusic {
    async fn search(
        &self,
        query: &str,
        kind: SearchKind,
        cursor: Option<&str>,
    ) -> AppResult<Page<Item>> {
        let body = match (cursor, search_params(kind)) {
            (Some(cursor), _) => json!({ "continuation": cursor }),
            (None, Some(params)) => json!({ "query": query, "params": params }),
            (None, None) => json!({ "query": query }),
        };
        parse::search(&self.api.call(Client::WebMusic, "search", body).await?)
    }

    async fn track(&self, id: &str) -> AppResult<Track> {
        let body = json!({ "videoId": id, "isAudioOnly": true });
        parse::track(id, &self.api.call(Client::WebMusic, "next", body).await?)
    }

    async fn artist(&self, id: &str) -> AppResult<Artist> {
        parse::artist(id, &self.browse(id).await?)
    }

    async fn album(&self, id: &str) -> AppResult<Album> {
        parse::album(id, &self.browse(id).await?)
    }

    async fn playlist(&self, id: &str) -> AppResult<Playlist> {
        let mut playlist = parse::playlist(id, &self.browse(&format!("VL{id}")).await?)?;
        // Anonymous continuations sometimes restart from the top instead of
        // moving on. Follow them here and keep only tracks not seen yet, so
        // callers never receive repeats; stop once a page adds nothing.
        let mut seen: HashSet<String> = playlist.tracks.iter().map(|t| t.id.clone()).collect();
        for _ in 0..MAX_PLAYLIST_PAGES {
            let Some(cursor) = playlist.next_cursor.take() else {
                break;
            };
            let page = self.playlist_page(&cursor).await?;
            let before = playlist.tracks.len();
            playlist
                .tracks
                .extend(page.items.into_iter().filter(|t| seen.insert(t.id.clone())));
            if playlist.tracks.len() == before {
                break;
            }
            playlist.next_cursor = page.next_cursor;
        }
        Ok(playlist)
    }

    async fn playlist_page(&self, cursor: &str) -> AppResult<Page<Track>> {
        let body = json!({ "continuation": cursor });
        parse::playlist_page(&self.api.call(Client::WebMusic, "browse", body).await?)
    }

    async fn home(&self) -> AppResult<Vec<Shelf>> {
        parse::home(&self.browse("FEmusic_home").await?)
    }
}

impl YouTubeMusic {
    async fn browse(&self, id: &str) -> AppResult<serde_json::Value> {
        self.api
            .call(Client::WebMusic, "browse", json!({ "browseId": id }))
            .await
    }
}

#[async_trait]
impl StreamProvider for YouTubeMusic {
    async fn audio_formats(&self, track_id: &str) -> AppResult<Vec<AudioFormat>> {
        // Try each media client in turn, like youtube_explode_dart's getManifest.
        // A track that is gone stays gone; other failures move on to the next client.
        let mut last = AppError::SourceChanged("no media client");
        for client in [Client::Player, Client::PlayerIos] {
            let body = json!({ "videoId": track_id });
            let result = match self.api.call(client, "player", body).await {
                Ok(response) => player::audio_formats(&response),
                Err(error) => Err(error),
            };
            match result {
                Ok(formats) => return Ok(formats),
                Err(error @ AppError::TrackUnavailable(_)) => return Err(error),
                Err(error) => {
                    tracing::info!(track = track_id, ?client, %error, "media client failed");
                    last = error;
                }
            }
        }
        Err(last)
    }
}

#[async_trait]
impl LyricsProvider for YouTubeMusic {
    fn name(&self) -> &'static str {
        "youtube_music"
    }

    async fn lyrics(&self, track: &Track) -> AppResult<Option<Lyrics>> {
        let body = json!({ "videoId": track.id, "isAudioOnly": true });
        let next = self.api.call(Client::WebMusic, "next", body).await?;
        let Some(id) = parse::lyrics_id(&next) else {
            return Ok(None);
        };
        // Only the Android client's answer carries line timings.
        let body = json!({ "browseId": id });
        match self.api.call(Client::AndroidMusic, "browse", body).await {
            Ok(page) => Ok(parse::lyrics(&page)),
            Err(AppError::SourceStatus(404)) => Ok(None),
            Err(error) => Err(error),
        }
    }
}
