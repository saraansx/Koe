//! Shapes below mirror real responses, reduced to the fields that are read.

use serde_json::{json, Value};

use super::*;

fn run(text: &str) -> Value {
    json!({ "text": text })
}

fn linked(text: &str, id: &str, kind: &str) -> Value {
    json!({ "text": text, "navigationEndpoint": endpoint(id, kind) })
}

fn endpoint(id: &str, kind: &str) -> Value {
    json!({ "browseEndpoint": {
        "browseId": id,
        "browseEndpointContextSupportedConfigs": {
            "browseEndpointContextMusicConfig": { "pageType": format!("MUSIC_PAGE_TYPE_{kind}") }
        }
    } })
}

fn row(id: &str, columns: Vec<Vec<Value>>) -> Value {
    let columns: Vec<Value> = columns
        .into_iter()
        .map(|runs| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } }))
        .collect();
    json!({ "musicResponsiveListItemRenderer": {
        "flexColumns": columns, "playlistItemData": { "videoId": id }
    } })
}

fn only_track(entry: Value) -> Track {
    match item(&entry) {
        Some(Item::Track(track)) => track,
        other => panic!("expected a track, got {other:?}"),
    }
}

#[test]
fn reads_a_song_row() {
    let track = only_track(row(
        "aaaaaaaaaa1",
        vec![
            vec![run("Title")],
            vec![
                linked("One", "UC1", "ARTIST"),
                run(" & "),
                run("Two"),
                run(" • "),
                linked("Record", "MPREb_1", "ALBUM"),
                run(" • "),
                run("1:02:03"),
            ],
            vec![run("3.7B plays")],
        ],
    ));
    let names: Vec<_> = track
        .artists
        .iter()
        .map(|a| (a.name.as_str(), a.id.as_deref()))
        .collect();
    assert_eq!(names, [("One", Some("UC1")), ("Two", None)]);
    assert_eq!(track.album.unwrap().id.as_deref(), Some("MPREb_1"));
    assert_eq!(track.duration_seconds, Some(3723));
}

#[test]
fn unlinked_artists_are_not_confused_with_labels_or_counts() {
    let line = |parts: &[&str]| {
        let mut runs = Vec::new();
        for part in parts {
            if !runs.is_empty() {
                runs.push(run(" • "));
            }
            runs.push(run(part));
        }
        only_track(row("aaaaaaaaaa1", vec![vec![run("T")], runs])).artists
    };
    assert_eq!(line(&["Video", "Someone", "10M views"])[0].name, "Someone");
    assert!(line(&["Song", "1.3K plays"]).is_empty());
}

#[test]
fn skips_podcasts_and_profiles() {
    let episode = row("aaaaaaaaaa1", vec![vec![run("T")], vec![run("Episode")]]);
    assert!(item(&episode).is_none());
    let mut profile = row("aaaaaaaaaa1", vec![vec![run("T")], vec![run("Profile")]]);
    profile["musicResponsiveListItemRenderer"]["navigationEndpoint"] =
        endpoint("UC9", "USER_CHANNEL");
    assert!(item(&profile).is_none());
}

#[test]
fn reads_tiles_by_link_type() {
    let tile = |id: &str, kind: &str, subtitle: Vec<Value>| {
        item(&json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [run("Name")] },
            "subtitle": { "runs": subtitle },
            "navigationEndpoint": endpoint(id, kind),
        } }))
    };
    let Some(Item::Album(album)) = tile(
        "MPREb_1",
        "ALBUM",
        vec![run("Single"), run(" • "), run("2025")],
    ) else {
        panic!()
    };
    assert_eq!(album.kind.as_deref(), Some("Single"));
    assert_eq!(album.year.as_deref(), Some("2025"));
    assert!(album.artists.is_empty());

    let subtitle = vec![run("Playlist"), run(" • "), run("Someone")];
    let Some(Item::Playlist(playlist)) = tile("VLPL123", "PLAYLIST", subtitle) else {
        panic!()
    };
    assert_eq!(playlist.id, "PL123");
    assert_eq!(playlist.subtitle.as_deref(), Some("Someone"));
}

#[test]
fn follows_search_pages() {
    let first = json!({ "contents": { "tabbedSearchResultsRenderer": { "tabs": [ { "tabRenderer": {
        "content": { "sectionListRenderer": { "contents": [ { "musicShelfRenderer": {
            "contents": [row("aaaaaaaaaa1", vec![vec![run("T")]]), row("aaaaaaaaaa1", vec![vec![run("T")]])],
            "continuations": [ { "nextContinuationData": { "continuation": "next" } } ],
        } } ] } }
    } } ] } } });
    let page = search(&first).unwrap();
    assert_eq!(page.items.len(), 1, "duplicates are dropped");
    assert_eq!(page.next_cursor.as_deref(), Some("next"));

    let last = json!({ "continuationContents": { "musicShelfContinuation": {
        "contents": [row("aaaaaaaaaa2", vec![vec![run("T")]])]
    } } });
    let page = search(&last).unwrap();
    assert_eq!((page.items.len(), page.next_cursor), (1, None));
}

#[test]
fn keeps_playlist_order_and_cursor() {
    let items = json!([
        row("aaaaaaaaaa3", vec![vec![run("C")]]),
        row("aaaaaaaaaa1", vec![vec![run("A")]]),
        { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "more" } } } },
    ]);
    let page = playlist_page(&json!({ "onResponseReceivedActions": [
        { "appendContinuationItemsAction": { "continuationItems": items } }
    ] }))
    .unwrap();
    let ids: Vec<_> = page.items.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["aaaaaaaaaa3", "aaaaaaaaaa1"]);
    assert_eq!(page.next_cursor.as_deref(), Some("more"));
}

#[test]
fn tells_missing_pages_from_changed_ones() {
    let empty = json!({ "microformat": {} });
    assert!(matches!(album("x", &empty), Err(AppError::NotFound(_))));
    assert!(matches!(artist("x", &empty), Err(AppError::NotFound(_))));
    let changed = json!({ "contents": { "somethingNew": {} } });
    assert!(matches!(
        playlist("x", &changed),
        Err(AppError::SourceChanged(_))
    ));
}

#[test]
fn lyrics_are_synced_only_when_every_line_is_timed() {
    let page = |lines: Value| {
        json!({ "contents": { "elementRenderer": { "newElement": { "type": { "componentType": {
            "model": { "timedLyricsModel": { "lyricsData": {
                "timedLyricsData": lines, "sourceMessage": "Source: Somewhere"
            } } }
        } } } } } })
    };
    let timed = json!({ "lyricLine": "la", "cueRange": { "startTimeMilliseconds": "1500" } });
    let synced = lyrics(&page(json!([timed]))).unwrap();
    assert!(synced.synced);
    assert_eq!(synced.lines[0].start_ms, Some(1500));
    assert_eq!(synced.source, "Somewhere");

    let mixed = lyrics(&page(json!([timed, { "lyricLine": "la" }]))).unwrap();
    assert!(!mixed.synced && mixed.lines[0].start_ms.is_none());
    assert!(lyrics(&page(json!([]))).is_none());
}

#[test]
fn upsizes_square_artwork() {
    let thumbs = thumbnails(&json!({ "thumbnails": [
        { "url": "https://yt3.googleusercontent.com/x=w120-h120-l90-rj", "width": 120, "height": 120 }
    ] }));
    assert_eq!(
        thumbs[1].url,
        "https://yt3.googleusercontent.com/x=w544-h544-l90-rj"
    );
}
