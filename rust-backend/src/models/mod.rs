mod artist;
mod collection;
mod lyrics;
mod stream;
mod track;

pub use artist::{Artist, ArtistSummary, Shelf};
pub use collection::{
    Album, AlbumSummary, LocalPlaylist, LocalPlaylistEntry, LocalPlaylistSummary, Playlist,
    PlaylistSummary,
};
pub use lyrics::{Lyrics, LyricsLine};
pub use stream::{AudioFormat, Container, Quality, StreamInfo};
pub use track::{AlbumRef, ArtistRef, Thumbnail, Track};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Item {
    Track(Track),
    Artist(ArtistSummary),
    Album(AlbumSummary),
    Playlist(PlaylistSummary),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Opaque; pass back as `cursor` to get the next page.
    pub next_cursor: Option<String>,
}
