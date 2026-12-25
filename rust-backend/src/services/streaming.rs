use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    body::Body,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
};
use moka::{future::Cache, Expiry};
use reqwest::Url;

use crate::{
    config::Config,
    errors::{AppError, AppResult},
    models::{AudioFormat, Container, Quality, StreamInfo},
    providers::StreamProvider,
};

/// URLs are dropped this long before the source's own expiry, so playback that
/// starts from a cached URL does not run into it.
const EXPIRY_MARGIN: Duration = Duration::from_secs(300);
const FORWARDED: [header::HeaderName; 5] = [
    header::CONTENT_TYPE,
    header::CONTENT_LENGTH,
    header::CONTENT_RANGE,
    header::ACCEPT_RANGES,
    header::LAST_MODIFIED,
];

type Formats = Arc<Vec<AudioFormat>>;

/// Resolves audio and relays it to the player.
///
/// The player never sees the source's media URL: those URLs are tied to the
/// address that resolved them and expire, so the server keeps them, renews
/// them when they lapse and relays the bytes, range requests included.
pub struct Streaming {
    provider: Arc<dyn StreamProvider>,
    formats: Cache<String, Formats>,
    http: reqwest::Client,
    media_domain: String,
    allow_http_media: bool,
}

struct UntilExpiry;

impl Expiry<String, Formats> for UntilExpiry {
    fn expire_after_create(&self, _: &String, formats: &Formats, _: Instant) -> Option<Duration> {
        let soonest = formats.iter().map(|f| f.expires_at).min()?;
        let left = soonest.saturating_sub(unix_now());
        Some(Duration::from_secs(left).saturating_sub(EXPIRY_MARGIN))
    }
}

impl Streaming {
    pub fn new(provider: Arc<dyn StreamProvider>, config: &Config) -> Result<Self, reqwest::Error> {
        Ok(Self {
            provider,
            formats: Cache::builder()
                .max_capacity(500)
                .expire_after(UntilExpiry)
                .build(),
            // No overall timeout: a song can take minutes to relay. Stalls are
            // caught by the read timeout instead.
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .read_timeout(config.request_timeout)
                .build()?,
            media_domain: config.media_domain.clone(),
            allow_http_media: config.allow_http_media,
        })
    }

    async fn resolve(&self, id: &str, fresh: bool) -> AppResult<Formats> {
        if fresh {
            self.formats.invalidate(id).await;
        }
        self.formats
            .try_get_with(id.to_string(), async {
                let formats = self.provider.audio_formats(id).await?;
                if formats.is_empty() {
                    return Err(AppError::TrackUnavailable("it has no audio stream".into()));
                }
                Ok(Arc::new(formats))
            })
            .await
            .map_err(|error: Arc<AppError>| (*error).clone())
    }

    /// Resolves the stream and describes it. Succeeds only once a playable
    /// rendition exists.
    pub async fn info(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
    ) -> AppResult<StreamInfo> {
        let formats = self.resolve(id, false).await?;
        let format = choose(&formats, quality, container);
        Ok(StreamInfo {
            track_id: id.into(),
            url: audio_path(id, quality, container),
            mime_type: format.mime_type.clone(),
            bitrate: format.bitrate,
            content_length: format.content_length,
            duration_ms: format.duration_ms,
            expires_at: format.expires_at.saturating_sub(EXPIRY_MARGIN.as_secs()),
        })
    }

    /// Relays the audio. If the source rejects a cached URL as expired, the
    /// stream is resolved again once and the request repeated.
    pub async fn relay(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
        request: &HeaderMap,
    ) -> AppResult<Response> {
        for fresh in [false, true] {
            let formats = self.resolve(id, fresh).await?;
            let format = choose(&formats, quality, container);
            let url = self.checked(&format.url)?;
            let mut upstream = self.http.get(url);
            if let Some(range) = request.get(header::RANGE) {
                upstream = upstream.header(header::RANGE, range);
            }
            let response = upstream.send().await?;
            let status = response.status();
            if matches!(status.as_u16(), 403 | 410) && !fresh {
                tracing::info!(track = id, %status, "media URL rejected, resolving again");
                continue;
            }
            if status.is_success() || status == StatusCode::RANGE_NOT_SATISFIABLE {
                return Ok(relayed(response));
            }
            return Err(match status.as_u16() {
                403 => AppError::SourceRefused("the media server denied the stream".into()),
                429 => AppError::SourceBusy,
                code => AppError::SourceStatus(code),
            });
        }
        unreachable!("the second pass always returns")
    }

    /// Only ever fetch media from the source's media hosts.
    fn checked(&self, raw: &str) -> AppResult<Url> {
        let url = Url::parse(raw).map_err(|_| AppError::SourceChanged("media URL"))?;
        let host = url.host_str().unwrap_or_default();
        let domain = &self.media_domain;
        let host_ok = host == domain || host.ends_with(&format!(".{domain}"));
        let scheme_ok =
            url.scheme() == "https" || (self.allow_http_media && url.scheme() == "http");
        if host_ok && scheme_ok {
            Ok(url)
        } else {
            Err(AppError::SourceChanged("media host"))
        }
    }
}

fn relayed(upstream: reqwest::Response) -> Response {
    let mut response = Response::builder().status(upstream.status().as_u16());
    for name in FORWARDED {
        if let Some(value) = upstream.headers().get(&name) {
            response = response.header(&name, value);
        }
    }
    response
        .header(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))
        .body(Body::from_stream(upstream.bytes_stream()))
        .expect("forwarded headers are valid")
}

/// Bitrate ladder per container: low takes the smallest, medium the middle,
/// high the largest. Falls back to the other container if needed.
pub fn choose(formats: &[AudioFormat], quality: Quality, container: Container) -> &AudioFormat {
    let mut pool: Vec<&AudioFormat> = formats
        .iter()
        .filter(|f| f.container == container)
        .collect();
    if pool.is_empty() {
        pool = formats.iter().collect();
    }
    pool.sort_by_key(|f| f.bitrate);
    let index = match quality {
        Quality::Low => 0,
        Quality::Medium => pool.len() / 2,
        Quality::High => pool.len() - 1,
    };
    pool[index]
}

pub fn audio_path(id: &str, quality: Quality, container: Container) -> String {
    let quality = match quality {
        Quality::Low => "low",
        Quality::Medium => "medium",
        Quality::High => "high",
    };
    let container = match container {
        Container::Mp4 => "mp4",
        Container::Webm => "webm",
    };
    format!("/api/tracks/{id}/audio?quality={quality}&container={container}")
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(container: Container, bitrate: u32) -> AudioFormat {
        AudioFormat {
            url: format!("https://r1.googlevideo.com/{bitrate}"),
            mime_type: String::new(),
            container,
            bitrate,
            content_length: None,
            duration_ms: None,
            expires_at: 0,
        }
    }

    #[test]
    fn chooses_by_quality_within_a_container() {
        let all = [
            format(Container::Webm, 160),
            format(Container::Mp4, 130),
            format(Container::Mp4, 48),
            format(Container::Webm, 50),
        ];
        assert_eq!(choose(&all, Quality::High, Container::Mp4).bitrate, 130);
        assert_eq!(choose(&all, Quality::Low, Container::Mp4).bitrate, 48);
        assert_eq!(choose(&all, Quality::High, Container::Webm).bitrate, 160);
        assert_eq!(
            choose(&all[1..3], Quality::High, Container::Webm).bitrate,
            130
        );
    }
}
