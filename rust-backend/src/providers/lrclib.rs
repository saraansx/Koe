use std::{sync::LazyLock, time::Duration};

use async_trait::async_trait;
use regex::Regex;
use reqwest::StatusCode;
use serde::Deserialize;

use super::LyricsProvider;
use crate::{
    errors::{AppError, AppResult},
    models::{Lyrics, LyricsLine, Track},
};

/// Client for the public LRCLIB lyrics database.
pub struct Lrclib {
    http: reqwest::Client,
    base_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

impl Lrclib {
    pub fn new(base_url: String, timeout: Duration) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent(concat!("koe-backend/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { http, base_url })
    }
}

#[async_trait]
impl LyricsProvider for Lrclib {
    fn name(&self) -> &'static str {
        "lrclib"
    }

    async fn lyrics(&self, track: &Track) -> AppResult<Option<Lyrics>> {
        let Some(artist) = track.artists.first() else {
            return Ok(None);
        };
        let mut query = vec![
            ("track_name", track.title.clone()),
            ("artist_name", artist.name.clone()),
        ];
        if let Some(album) = &track.album {
            query.push(("album_name", album.title.clone()));
        }
        if let Some(duration) = track.duration_seconds {
            query.push(("duration", duration.to_string()));
        }
        let response = self
            .http
            .get(format!("{}/api/get", self.base_url))
            .query(&query)
            .send()
            .await?;
        match response.status() {
            StatusCode::NOT_FOUND => return Ok(None),
            StatusCode::TOO_MANY_REQUESTS => return Err(AppError::SourceBusy),
            status if !status.is_success() => {
                return Err(AppError::SourceStatus(status.as_u16()));
            }
            _ => {}
        }
        Ok(to_lyrics(response.json().await?))
    }
}

fn to_lyrics(record: Record) -> Option<Lyrics> {
    let synced = record.synced_lyrics.map(|l| parse_lrc(&l));
    if let Some(lines) = synced.filter(|l| !l.is_empty()) {
        return Some(Lyrics {
            synced: true,
            source: "LRCLIB".into(),
            lines,
        });
    }
    let plain = record.plain_lyrics.filter(|l| !l.trim().is_empty())?;
    Some(Lyrics {
        synced: false,
        source: "LRCLIB".into(),
        lines: plain
            .lines()
            .map(|text| LyricsLine {
                start_ms: None,
                text: text.trim().into(),
            })
            .collect(),
    })
}

/// Parses `[mm:ss.xx]text`. A line may carry several stamps; metadata tags are skipped.
fn parse_lrc(source: &str) -> Vec<LyricsLine> {
    static STAMP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]").unwrap());
    let mut lines = Vec::new();
    for raw in source.lines() {
        let mut rest = raw;
        let mut starts = Vec::new();
        while let Some(found) = STAMP.captures(rest) {
            let number = |i: usize| found.get(i).map_or(0, |m| m.as_str().parse().unwrap_or(0));
            let digits = found.get(3).map_or(0, |m| m.len() as u32);
            let millis: u64 = number(3) * 10u64.pow(3 - digits);
            starts.push(number(1) * 60_000 + number(2) * 1000 + millis);
            rest = &rest[found[0].len()..];
        }
        lines.extend(starts.into_iter().map(|start| LyricsLine {
            start_ms: Some(start),
            text: rest.trim().into(),
        }));
    }
    lines.sort_by_key(|line| line.start_ms);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_stamps() {
        let lines = parse_lrc("[ar:Someone]\n[01:02.5]b\n[00:01.25][02:00.123] a\nno stamp\n");
        let flat: Vec<_> = lines
            .iter()
            .map(|l| (l.start_ms.unwrap(), l.text.as_str()))
            .collect();
        assert_eq!(flat, [(1250, "a"), (62_500, "b"), (120_123, "a")]);
    }

    #[test]
    fn prefers_synced_and_handles_instrumentals() {
        let record = |s: Option<&str>, p: Option<&str>| Record {
            synced_lyrics: s.map(Into::into),
            plain_lyrics: p.map(Into::into),
        };
        assert!(
            to_lyrics(record(Some("[00:01.00]x"), Some("x")))
                .unwrap()
                .synced
        );
        assert!(!to_lyrics(record(Some(""), Some("x"))).unwrap().synced);
        assert!(to_lyrics(record(None, None)).is_none());
    }
}
