//! The relay against a local stand-in for the media host: range requests,
//! renewal of rejected URLs, and the host allowlist.

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use koe_backend::{
    config::Config,
    errors::{AppError, AppResult},
    models::{AudioFormat, Container, Quality},
    providers::StreamProvider,
    services::streaming::Streaming,
};

const AUDIO: &[u8] = b"0123456789abcdefghij";

/// Hands out URL generation 1, 2, ...; the media host rejects generation 1.
struct Provider {
    base: String,
    resolved: AtomicUsize,
}

#[async_trait]
impl StreamProvider for Provider {
    async fn audio_formats(&self, _: &str) -> AppResult<Vec<AudioFormat>> {
        let generation = self.resolved.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(vec![AudioFormat {
            url: format!("{}/media?gen={generation}", self.base),
            mime_type: "audio/mp4".into(),
            container: Container::Mp4,
            bitrate: 128_000,
            content_length: Some(AUDIO.len() as u64),
            duration_ms: Some(1000),
            expires_at: u64::MAX / 2,
        }])
    }
}

#[derive(serde::Deserialize)]
struct Gen {
    #[serde(rename = "gen")]
    generation: usize,
}

async fn media(Query(q): Query<Gen>, headers: HeaderMap) -> Response {
    if q.generation == 1 {
        return StatusCode::FORBIDDEN.into_response();
    }
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes="))
        .and_then(|v| v.split_once('-'));
    match range {
        Some((start, end)) => {
            let start: usize = start.parse().unwrap();
            let end: usize = end.parse().unwrap_or(AUDIO.len() - 1);
            (
                StatusCode::PARTIAL_CONTENT,
                [
                    (header::CONTENT_TYPE, "audio/mp4".to_string()),
                    (
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{}", AUDIO.len()),
                    ),
                ],
                AUDIO[start..=end].to_vec(),
            )
                .into_response()
        }
        None => ([(header::CONTENT_TYPE, "audio/mp4")], AUDIO).into_response(),
    }
}

async fn setup(media_domain: &str) -> (Streaming, Arc<Provider>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let app: Router = Router::new().route("/media", get(media)).with_state(());
        axum::serve(listener, app).await.unwrap();
    });
    let provider = Arc::new(Provider {
        base,
        resolved: AtomicUsize::new(0),
    });
    let config = Config {
        media_domain: media_domain.into(),
        allow_http_media: true,
        ..Config::default()
    };
    (Streaming::new(provider.clone(), &config).unwrap(), provider)
}

async fn body(response: Response) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec()
}

#[tokio::test]
async fn renews_a_rejected_url_and_relays_ranges() {
    let (streaming, provider) = setup("127.0.0.1").await;
    let mut headers = HeaderMap::new();
    headers.insert(header::RANGE, "bytes=10-14".parse().unwrap());

    let response = streaming
        .relay("aaaaaaaaaaa", Quality::High, Container::Mp4, &headers)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.headers()[header::CONTENT_RANGE], "bytes 10-14/20");
    assert_eq!(body(response).await, b"abcde");
    assert_eq!(
        provider.resolved.load(Ordering::SeqCst),
        2,
        "resolved again once"
    );

    // The renewed URL is cached: the next request resolves nothing.
    let response = streaming
        .relay(
            "aaaaaaaaaaa",
            Quality::High,
            Container::Mp4,
            &HeaderMap::new(),
        )
        .await
        .unwrap();
    assert_eq!(body(response).await, AUDIO);
    assert_eq!(provider.resolved.load(Ordering::SeqCst), 2);

    let info = streaming
        .info("aaaaaaaaaaa", Quality::High, Container::Mp4)
        .await
        .unwrap();
    assert_eq!(
        info.url,
        "/api/tracks/aaaaaaaaaaa/audio?quality=high&container=mp4"
    );
}

#[tokio::test]
async fn refuses_media_from_other_hosts() {
    let (streaming, _) = setup("googlevideo.com").await;
    let error = streaming
        .relay(
            "aaaaaaaaaaa",
            Quality::High,
            Container::Mp4,
            &HeaderMap::new(),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::SourceChanged("media host")));
}
