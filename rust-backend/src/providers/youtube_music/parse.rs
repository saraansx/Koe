//! Turns InnerTube page descriptions into models. The pages describe UI, not
//! data, so fields are found by link type (artist, album, ...) where possible.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::{
    errors::{AppError, AppResult},
    models::{
        Album, AlbumRef, AlbumSummary, Artist, ArtistRef, ArtistSummary, Item, Lyrics, LyricsLine,
        Page, Playlist, PlaylistSummary, Shelf, Thumbnail, Track,
    },
};

const SEPARATOR: &str = " • ";

// ---------------------------------------------------------------- pages

pub fn search(page: &Value) -> AppResult<Page<Item>> {
    if let Some(shelf) = page.pointer("/continuationContents/musicShelfContinuation") {
        return Ok(Page {
            items: list(&shelf["contents"]).filter_map(item).collect(),
            next_cursor: next_token(shelf),
        });
    }
    let sections = page
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(Value::as_array)
        .ok_or(AppError::SourceChanged("search page"))?;

    let mut items = Vec::new();
    let mut next_cursor = None;
    for section in sections {
        if let Some(card) = section.get("musicCardShelfRenderer") {
            items.extend(top_result(card));
            items.extend(list(&card["contents"]).filter_map(item));
        } else if let Some(shelf) = section.get("musicShelfRenderer") {
            items.extend(list(&shelf["contents"]).filter_map(item));
            next_cursor = next_token(shelf);
        } else if let Some(group) = section.get("itemSectionRenderer") {
            items.extend(list(&group["contents"]).filter_map(item));
        }
    }
    let mut seen = std::collections::HashSet::new();
    items.retain(|item| seen.insert(identity(item)));
    Ok(Page { items, next_cursor })
}

pub fn track(id: &str, page: &Value) -> AppResult<Track> {
    let tab = watch_tabs(page)
        .next()
        .ok_or(AppError::SourceChanged("watch page"))?;
    // Unknown ids still get a page, but one with an empty queue.
    let row = list(
        &tab["content"]["musicQueueRenderer"]["content"]["playlistPanelRenderer"]["contents"],
    )
    .find_map(|entry| {
        let row = entry.get("playlistPanelVideoRenderer").or_else(|| {
            entry.pointer(
                "/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer",
            )
        })?;
        (row["videoId"] == id).then_some(row)
    })
    .ok_or(AppError::NotFound("Track"))?;
    let byline = segments(&row["longBylineText"]);
    Ok(Track {
        id: id.into(),
        title: text(&row["title"]).ok_or(AppError::SourceChanged("track title"))?,
        artists: artists(&byline),
        album: album_ref(&byline),
        duration_seconds: text(&row["lengthText"]).and_then(|t| duration(&t)),
        thumbnails: thumbnails(&row["thumbnail"]),
        explicit: explicit(row),
    })
}

pub fn artist(id: &str, page: &Value) -> AppResult<Artist> {
    let sections = single_column(page).ok_or_else(|| missing(page, "Artist"))?;
    let header = page
        .pointer("/header/musicImmersiveHeaderRenderer")
        .or_else(|| page.pointer("/header/musicVisualHeaderRenderer"))
        .ok_or(AppError::SourceChanged("artist header"))?;

    let mut top_tracks = Vec::new();
    let mut songs_playlist_id = None;
    for section in sections {
        if let Some(songs) = section.get("musicShelfRenderer") {
            top_tracks = tracks(&songs["contents"]);
            songs_playlist_id = songs
                .pointer("/title/runs/0")
                .and_then(link)
                .and_then(|link| link.id.strip_prefix("VL").map(String::from));
            break;
        }
    }
    Ok(Artist {
        id: id.into(),
        name: text(&header["title"]).ok_or(AppError::SourceChanged("artist name"))?,
        description: text(&header["description"]),
        audience: text(&header["monthlyListenerCount"]),
        thumbnails: thumbnails(&header["thumbnail"]),
        top_tracks,
        songs_playlist_id,
        shelves: shelves(sections),
    })
}

pub fn album(id: &str, page: &Value) -> AppResult<Album> {
    let (header, sections) = two_columns(page, "Album")?;
    let subtitle = segments(&header["subtitle"]);
    let summary = AlbumSummary {
        id: id.into(),
        title: text(&header["title"]).ok_or(AppError::SourceChanged("album title"))?,
        kind: subtitle.first().map(|s| s.text()),
        year: subtitle.iter().map(Segment::text).find(|t| is_year(t)),
        artists: artists(&segments(&header["straplineTextOne"])),
        thumbnails: thumbnails(&header["thumbnail"]),
        explicit: explicit(header),
    };
    let mut tracks: Vec<Track> = sections
        .iter()
        .filter_map(|s| s.get("musicShelfRenderer"))
        .flat_map(|shelf| tracks(&shelf["contents"]))
        .collect();
    // Album rows leave out what the header already says.
    for track in &mut tracks {
        if track.artists.is_empty() {
            track.artists.clone_from(&summary.artists);
        }
        if track.thumbnails.is_empty() {
            track.thumbnails.clone_from(&summary.thumbnails);
        }
        track.album = Some(AlbumRef {
            id: Some(id.into()),
            title: summary.title.clone(),
        });
    }
    Ok(Album {
        summary,
        description: header
            .pointer("/description/musicDescriptionShelfRenderer/description")
            .and_then(text),
        tracks,
    })
}

pub fn playlist(id: &str, page: &Value) -> AppResult<Playlist> {
    let (header, sections) = two_columns(page, "Playlist")?;
    let contents = sections
        .iter()
        .find_map(|s| s.get("musicPlaylistShelfRenderer"))
        .map_or(&Value::Null, |shelf| &shelf["contents"]);
    Ok(Playlist {
        id: id.into(),
        title: text(&header["title"]).ok_or(AppError::SourceChanged("playlist title"))?,
        author: header
            .pointer("/facepile/avatarStackViewModel/text/content")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| text(&header["straplineTextOne"])),
        description: header
            .pointer("/description/musicDescriptionShelfRenderer/description")
            .and_then(text),
        stats: text(&header["secondSubtitle"]),
        thumbnails: thumbnails(&header["thumbnail"]),
        tracks: tracks(contents),
        next_cursor: continuation_item(contents),
    })
}

pub fn playlist_page(page: &Value) -> AppResult<Page<Track>> {
    let items = list(&page["onResponseReceivedActions"])
        .find_map(|action| action.pointer("/appendContinuationItemsAction/continuationItems"))
        .ok_or(AppError::NotFound("Playlist page"))?;
    Ok(Page {
        items: tracks(items),
        next_cursor: continuation_item(items),
    })
}

pub fn home(page: &Value) -> AppResult<Vec<Shelf>> {
    let sections = single_column(page).ok_or(AppError::SourceChanged("home page"))?;
    Ok(shelves(sections))
}

pub fn lyrics_id(watch_page: &Value) -> Option<String> {
    watch_tabs(watch_page).find_map(|tab| {
        let id = tab.pointer("/endpoint/browseEndpoint/browseId")?.as_str()?;
        id.starts_with("MPLY").then(|| id.to_string())
    })
}

pub fn lyrics(page: &Value) -> Option<Lyrics> {
    let data = page.pointer(
        "/contents/elementRenderer/newElement/type/componentType/model/timedLyricsModel/lyricsData",
    )?;
    let mut lines: Vec<LyricsLine> = list(&data["timedLyricsData"])
        .map(|line| LyricsLine {
            start_ms: line
                .pointer("/cueRange/startTimeMilliseconds")
                .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok())),
            text: line["lyricLine"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    let synced = lines.iter().all(|l| l.start_ms.is_some());
    if !synced {
        lines.iter_mut().for_each(|l| l.start_ms = None);
    }
    let source = data["sourceMessage"].as_str().unwrap_or("YouTube Music");
    Some(Lyrics {
        synced,
        source: source.trim_start_matches("Source: ").into(),
        lines,
    })
}

// ---------------------------------------------------------------- items

fn item(entry: &Value) -> Option<Item> {
    if let Some(row) = entry.get("musicResponsiveListItemRenderer") {
        list_row(row)
    } else {
        tile(entry.get("musicTwoRowItemRenderer")?)
    }
}

fn tracks(contents: &Value) -> Vec<Track> {
    list(contents)
        .filter_map(|entry| match item(entry) {
            Some(Item::Track(track)) => Some(track),
            _ => None,
        })
        .collect()
}

fn list_row(row: &Value) -> Option<Item> {
    let columns: Vec<&Value> = list(&row["flexColumns"])
        .map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"])
        .collect();
    let title = text(columns.first()?)?;
    let details: Vec<Segment> = columns[1..].iter().flat_map(|c| segments(c)).collect();
    if let Some(link) = link(row) {
        return linked_item(link, title, &details, row);
    }

    let watch = columns[0].pointer("/runs/0/navigationEndpoint/watchEndpoint");
    let id = row
        .pointer("/playlistItemData/videoId")
        .or_else(|| watch.and_then(|w| w.get("videoId")))?
        .as_str()?;
    let fixed = list(&row["fixedColumns"])
        .find_map(|c| text(&c["musicResponsiveListItemFixedColumnRenderer"]["text"]));
    let mut track = watchable(id, title, &details, watch, row)?;
    track.duration_seconds = fixed.and_then(|t| duration(&t)).or(track.duration_seconds);
    Some(Item::Track(track))
}

fn tile(tile: &Value) -> Option<Item> {
    titled(tile, &tile["navigationEndpoint"])
}

fn top_result(card: &Value) -> Option<Item> {
    titled(card, card.pointer("/title/runs/0/navigationEndpoint")?)
}

/// Tiles and the top-result card share one shape: title, subtitle and a target.
fn titled(value: &Value, endpoint: &Value) -> Option<Item> {
    let title = text(&value["title"])?;
    let details = segments(&value["subtitle"]);
    if let Some(link) = browse_link(endpoint) {
        return linked_item(link, title, &details, value);
    }
    let watch = endpoint.get("watchEndpoint")?;
    let id = watch["videoId"].as_str()?;
    watchable(id, title, &details, Some(watch), value).map(Item::Track)
}

fn watchable(
    id: &str,
    title: String,
    details: &[Segment],
    watch: Option<&Value>,
    value: &Value,
) -> Option<Track> {
    let kind = watch
        .and_then(|w| {
            w.pointer("/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        })
        .and_then(Value::as_str);
    let is_episode = kind == Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE")
        || details.first().is_some_and(|s| s.text() == "Episode");
    if is_episode {
        return None;
    }
    Some(Track {
        id: id.into(),
        title,
        artists: artists(details),
        album: album_ref(details),
        duration_seconds: details.iter().find_map(|s| duration(&s.text())),
        thumbnails: thumbnails(&value["thumbnail"])
            .into_iter()
            .chain(thumbnails(&value["thumbnailRenderer"]))
            .collect(),
        explicit: explicit(value),
    })
}

fn linked_item(link: Link, title: String, details: &[Segment], value: &Value) -> Option<Item> {
    let thumbnails = thumbnails(&value["thumbnail"])
        .into_iter()
        .chain(thumbnails(&value["thumbnailRenderer"]))
        .collect();
    let words: Vec<String> = details.iter().map(Segment::text).collect();
    let subtitle = || {
        let rest: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .filter(|w| !is_type_label(w))
            .collect();
        (!rest.is_empty()).then(|| rest.join(SEPARATOR))
    };
    match link.kind {
        "MUSIC_PAGE_TYPE_ARTIST" => Some(Item::Artist(ArtistSummary {
            id: link.id.into(),
            name: title,
            subtitle: subtitle(),
            thumbnails,
        })),
        "MUSIC_PAGE_TYPE_ALBUM" => Some(Item::Album(AlbumSummary {
            id: link.id.into(),
            title,
            kind: words
                .iter()
                .find(|w| matches!(w.as_str(), "Album" | "Single" | "EP"))
                .cloned(),
            artists: artists(details),
            year: words.iter().find(|w| is_year(w)).cloned(),
            thumbnails,
            explicit: explicit(value),
        })),
        "MUSIC_PAGE_TYPE_PLAYLIST" => Some(Item::Playlist(PlaylistSummary {
            id: link.id.strip_prefix("VL").unwrap_or(link.id).into(),
            title,
            subtitle: subtitle(),
            thumbnails,
        })),
        // Profiles, podcasts and other pages this app has no view for.
        _ => None,
    }
}

fn identity(item: &Item) -> String {
    match item {
        Item::Track(t) => format!("t{}", t.id),
        Item::Artist(a) => format!("a{}", a.id),
        Item::Album(a) => format!("l{}", a.id),
        Item::Playlist(p) => format!("p{}", p.id),
    }
}

fn shelves(sections: &[Value]) -> Vec<Shelf> {
    sections
        .iter()
        .filter_map(|s| s.get("musicCarouselShelfRenderer"))
        .filter_map(|shelf| {
            let items: Vec<Item> = list(&shelf["contents"]).filter_map(item).collect();
            let title = text(&shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"])?;
            (!items.is_empty()).then_some(Shelf { title, items })
        })
        .collect()
}

// ---------------------------------------------------------------- page layout

fn single_column(page: &Value) -> Option<&Vec<Value>> {
    page.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")?
        .as_array()
}

fn two_columns<'a>(page: &'a Value, what: &'static str) -> AppResult<(&'a Value, &'a Vec<Value>)> {
    let root = page
        .pointer("/contents/twoColumnBrowseResultsRenderer")
        .ok_or_else(|| missing(page, what))?;
    let header = root
        .pointer("/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicResponsiveHeaderRenderer")
        .ok_or(AppError::SourceChanged("page header"))?;
    let sections = root
        .pointer("/secondaryContents/sectionListRenderer/contents")
        .and_then(Value::as_array)
        .ok_or(AppError::SourceChanged("page contents"))?;
    Ok((header, sections))
}

/// Unknown ids are answered with 200 and a page that has no contents at all.
fn missing(page: &Value, what: &'static str) -> AppError {
    if page.get("contents").is_none() {
        AppError::NotFound(what)
    } else {
        AppError::SourceChanged("page layout")
    }
}

fn watch_tabs(page: &Value) -> impl Iterator<Item = &Value> {
    page.pointer("/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs")
        .into_iter()
        .flat_map(list)
        .map(|tab| &tab["tabRenderer"])
}

fn next_token(shelf: &Value) -> Option<String> {
    let token = shelf.pointer("/continuations/0/nextContinuationData/continuation")?;
    token.as_str().map(String::from)
}

fn continuation_item(contents: &Value) -> Option<String> {
    let last = contents.as_array()?.last()?;
    let token =
        last.pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token")?;
    token.as_str().map(String::from)
}

// ---------------------------------------------------------------- fields

struct Link<'a> {
    id: &'a str,
    kind: &'a str,
}

fn link(value: &Value) -> Option<Link<'_>> {
    browse_link(&value["navigationEndpoint"])
}

fn browse_link(endpoint: &Value) -> Option<Link<'_>> {
    let browse = endpoint.get("browseEndpoint")?;
    Some(Link {
        id: browse["browseId"].as_str()?,
        kind: browse
            .pointer(
                "/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType",
            )
            .and_then(Value::as_str)
            .unwrap_or_default(),
    })
}

/// A piece of a "The Artist • The Album • 3:20" line.
struct Segment<'a>(Vec<&'a Value>);

impl Segment<'_> {
    fn text(&self) -> String {
        self.0.iter().filter_map(|r| r["text"].as_str()).collect()
    }

    fn has_link(&self, kinds: &[&str]) -> bool {
        self.0
            .iter()
            .any(|r| link(r).is_some_and(|l| kinds.contains(&l.kind)))
    }
}

fn segments(value: &Value) -> Vec<Segment<'_>> {
    let mut all = vec![Segment(Vec::new())];
    for run in list(&value["runs"]) {
        if run["text"] == SEPARATOR {
            all.push(Segment(Vec::new()));
        } else {
            all.last_mut().unwrap().0.push(run);
        }
    }
    all.retain(|s| !s.0.is_empty());
    all
}

fn artists(details: &[Segment]) -> Vec<ArtistRef> {
    const KINDS: [&str; 2] = ["MUSIC_PAGE_TYPE_ARTIST", "MUSIC_PAGE_TYPE_USER_CHANNEL"];
    let segment = details.iter().find(|s| s.has_link(&KINDS)).or_else(|| {
        details.iter().find(|s| {
            let text = s.text();
            !is_type_label(&text)
                && !is_count(&text)
                && !is_year(&text)
                && duration(&text).is_none()
                && !s.has_link(&["MUSIC_PAGE_TYPE_ALBUM"])
        })
    });
    let Some(segment) = segment else {
        return Vec::new();
    };
    segment
        .0
        .iter()
        .filter_map(|run| {
            let name = run["text"].as_str()?;
            // Joiners between names: ", ", " & ", " and ".
            if matches!(name.trim(), "," | "&" | "and" | "") {
                return None;
            }
            Some(ArtistRef {
                id: link(run)
                    .filter(|l| KINDS.contains(&l.kind))
                    .map(|l| l.id.into()),
                name: name.trim().into(),
            })
        })
        .collect()
}

fn album_ref(details: &[Segment]) -> Option<AlbumRef> {
    let segment = details
        .iter()
        .find(|s| s.has_link(&["MUSIC_PAGE_TYPE_ALBUM"]))?;
    Some(AlbumRef {
        id: segment.0.iter().find_map(|r| link(r)).map(|l| l.id.into()),
        title: segment.text(),
    })
}

fn is_type_label(text: &str) -> bool {
    matches!(
        text,
        "Song" | "Video" | "Artist" | "Album" | "Single" | "EP" | "Playlist"
    )
}

fn is_count(text: &str) -> bool {
    ["views", "plays", "view", "play"]
        .iter()
        .any(|unit| text.ends_with(&format!(" {unit}")))
}

fn is_year(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit())
}

fn explicit(value: &Value) -> bool {
    ["badges", "subtitleBadges", "subtitleBadge"]
        .iter()
        .flat_map(|key| list(&value[*key]))
        .any(|b| {
            b.pointer("/musicInlineBadgeRenderer/icon/iconType")
                .is_some_and(|icon| icon == "MUSIC_EXPLICIT_BADGE")
        })
}

fn thumbnails(value: &Value) -> Vec<Thumbnail> {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"=w\d+-h\d+").unwrap());
    let source = value
        .pointer("/musicThumbnailRenderer/thumbnail/thumbnails")
        .unwrap_or(&value["thumbnails"]);
    let mut all: Vec<Thumbnail> = list(source)
        .filter_map(|t| {
            Some(Thumbnail {
                url: t["url"].as_str()?.into(),
                width: t["width"].as_u64().unwrap_or(0) as u32,
                height: t["height"].as_u64().unwrap_or(0) as u32,
            })
        })
        .collect();
    // Rows only list tiny artwork, but the image host serves any requested size.
    if let Some(last) = all.last().filter(|t| t.width < 300 && t.width == t.height) {
        if last.url.contains("googleusercontent.com/") && SIZE.is_match(&last.url) {
            let url = SIZE.replace(&last.url, "=w544-h544").into_owned();
            all.push(Thumbnail {
                url,
                width: 544,
                height: 544,
            });
        }
    }
    all
}

/// Reads "3:20" or "1:02:03".
fn duration(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.iter().try_fold(0u32, |total, part| {
        let value: u32 = part.parse().ok()?;
        total.checked_mul(60)?.checked_add(value)
    })
}

fn text(value: &Value) -> Option<String> {
    let joined: String = list(&value["runs"])
        .filter_map(|r| r["text"].as_str())
        .collect();
    (!joined.trim().is_empty()).then_some(joined)
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
