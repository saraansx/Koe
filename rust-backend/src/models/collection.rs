use serde::Serialize;

use super::{ArtistRef, Thumbnail, Track};

#[derive(Debug, Clone, Serialize)]
pub struct AlbumSummary {
    pub id: String,
    pub title: String,
    /// "Album", "Single" or "EP".
    pub kind: Option<String>,
    pub artists: Vec<ArtistRef>,
    pub year: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
    pub explicit: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Album {
    #[serde(flatten)]
    pub summary: AlbumSummary,
    pub description: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistSummary {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    /// The source's own wording, e.g. "13K views • 9 tracks".
    pub stats: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
    pub tracks: Vec<Track>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlaylistSummary {
    pub id: i64,
    pub name: String,
    pub track_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlaylistEntry {
    pub entry_id: i64,
    pub track: Track,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalPlaylist {
    pub id: i64,
    pub name: String,
    pub entries: Vec<LocalPlaylistEntry>,
}
