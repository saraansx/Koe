use serde::Serialize;

use super::{Item, Thumbnail, Track};

#[derive(Debug, Clone, Serialize)]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
    pub subtitle: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
}

/// A titled row of mixed content, as on the home and artist pages.
#[derive(Debug, Clone, Serialize)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub audience: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
    pub top_tracks: Vec<Track>,
    /// Playlist holding the artist's full song list.
    pub songs_playlist_id: Option<String>,
    pub shelves: Vec<Shelf>,
}
