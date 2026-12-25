use std::{env, net::SocketAddr, num::NonZeroU32, str::FromStr, time::Duration};

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: SocketAddr,
    pub database_url: String,
    pub allowed_origins: Vec<String>,
    pub region: String,
    pub innertube_url: String,
    pub web_client_version: String,
    pub android_music_client_version: String,
    pub player_client_version: String,
    /// `None` disables LRCLIB.
    pub lrclib_url: Option<String>,
    pub request_timeout: Duration,
    pub cache_ttl: Duration,
    pub rate_limit_per_second: NonZeroU32,
    pub rate_limit_burst: NonZeroU32,
    pub upstream_concurrency: usize,
    /// Domain (and its subdomains) that media may be fetched from.
    pub media_domain: String,
    /// Media must be https. Only tests, which use a loopback server, relax this,
    /// so it has no environment variable.
    pub allow_http_media: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 8787)),
            database_url: "sqlite://koe-library.db".into(),
            allowed_origins: [
                "http://localhost:1420",
                "http://127.0.0.1:1420",
                "tauri://localhost",
                "http://tauri.localhost",
                "https://tauri.localhost",
            ]
            .map(String::from)
            .to_vec(),
            region: "US".into(),
            innertube_url: "https://youtubei.googleapis.com/youtubei/v1".into(),
            web_client_version: "1.20261201.01.00".into(),
            android_music_client_version: "7.21.50".into(),
            player_client_version: "1.60.19".into(),
            lrclib_url: Some("https://lrclib.net".into()),
            request_timeout: Duration::from_secs(12),
            cache_ttl: Duration::from_secs(1800),
            rate_limit_per_second: NonZeroU32::new(20).unwrap(),
            rate_limit_burst: NonZeroU32::new(60).unwrap(),
            upstream_concurrency: 8,
            media_domain: "googlevideo.com".into(),
            allow_http_media: false,
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let d = Self::default();
        let config = Self {
            bind: parsed("KOE_BIND", d.bind)?,
            database_url: parsed("KOE_DATABASE_URL", d.database_url)?,
            allowed_origins: match env::var("KOE_ALLOWED_ORIGINS") {
                Ok(list) => list
                    .split(',')
                    .map(|o| o.trim().to_string())
                    .filter(|o| !o.is_empty())
                    .collect(),
                Err(_) => d.allowed_origins,
            },
            region: parsed("KOE_REGION", d.region)?,
            innertube_url: parsed("KOE_INNERTUBE_URL", d.innertube_url)?
                .trim_end_matches('/')
                .to_string(),
            web_client_version: parsed("KOE_WEB_CLIENT_VERSION", d.web_client_version)?,
            android_music_client_version: parsed(
                "KOE_ANDROID_MUSIC_CLIENT_VERSION",
                d.android_music_client_version,
            )?,
            player_client_version: parsed("KOE_PLAYER_CLIENT_VERSION", d.player_client_version)?,
            lrclib_url: match env::var("KOE_LRCLIB_URL") {
                Ok(v) if v.trim().is_empty() || v.eq_ignore_ascii_case("off") => None,
                Ok(v) => Some(v.trim_end_matches('/').to_string()),
                Err(_) => d.lrclib_url,
            },
            request_timeout: seconds("KOE_REQUEST_TIMEOUT_SECS", d.request_timeout)?,
            cache_ttl: seconds("KOE_CACHE_TTL_SECS", d.cache_ttl)?,
            rate_limit_per_second: parsed("KOE_RATE_LIMIT_PER_SECOND", d.rate_limit_per_second)?,
            rate_limit_burst: parsed("KOE_RATE_LIMIT_BURST", d.rate_limit_burst)?,
            upstream_concurrency: parsed("KOE_UPSTREAM_CONCURRENCY", d.upstream_concurrency)?,
            media_domain: d.media_domain,
            allow_http_media: d.allow_http_media,
        };
        if config.upstream_concurrency == 0 {
            return Err("KOE_UPSTREAM_CONCURRENCY must be at least 1".into());
        }
        Ok(config)
    }
}

fn parsed<T: FromStr>(key: &str, default: T) -> Result<T, String> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => raw
            .trim()
            .parse()
            .map_err(|_| format!("{key} has an invalid value: {raw:?}")),
        _ => Ok(default),
    }
}

fn seconds(key: &str, default: Duration) -> Result<Duration, String> {
    parsed(key, default.as_secs()).map(Duration::from_secs)
}
