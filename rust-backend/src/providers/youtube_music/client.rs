use std::time::Duration;

use rand::Rng;
use reqwest::{header, StatusCode};
use serde_json::{json, Value};
use tokio::sync::Semaphore;

use crate::{
    config::Config,
    errors::{AppError, AppResult},
};

const ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, Copy)]
pub enum Client {
    /// Catalogue pages.
    WebMusic,
    /// Synced lyrics.
    AndroidMusic,
    /// Media lookups. Its answers carry ready-to-use URLs, without signature ciphers.
    Player,
    /// Second media client, tried when the first one fails (as youtube_explode_dart does).
    PlayerIos,
}

pub struct InnerTube {
    http: reqwest::Client,
    permits: Semaphore,
    config: Config,
}

impl InnerTube {
    pub fn new(config: &Config) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(config.request_timeout)
                .connect_timeout(Duration::from_secs(5))
                .build()?,
            permits: Semaphore::new(config.upstream_concurrency),
            config: config.clone(),
        })
    }

    /// Posts to an endpoint, retrying transient failures only. Refusals (4xx)
    /// are final: repeating them would just hammer the source.
    pub async fn call(&self, client: Client, endpoint: &str, body: Value) -> AppResult<Value> {
        let mut attempt = 1;
        loop {
            let error = match self.once(client, endpoint, &body).await {
                Ok(value) => return Ok(value),
                Err(error) => error,
            };
            let transient = match error {
                AppError::SourceTimeout | AppError::SourceUnreachable => true,
                AppError::SourceStatus(status) => status >= 500,
                _ => false,
            };
            if !transient || attempt == ATTEMPTS {
                return Err(error);
            }
            let wait = 200 * 2u64.pow(attempt) + rand::rng().random_range(0..150);
            tracing::debug!(endpoint, attempt, wait, %error, "retrying upstream call");
            tokio::time::sleep(Duration::from_millis(wait)).await;
            attempt += 1;
        }
    }

    async fn once(&self, client: Client, endpoint: &str, body: &Value) -> AppResult<Value> {
        let _permit = self
            .permits
            .acquire()
            .await
            .expect("semaphore is never closed");
        let (context, user_agent) = self.identity(client);
        let mut payload = body.clone();
        payload["context"] = json!({ "client": context });
        let url = format!("{}/{endpoint}?prettyPrint=false", self.config.innertube_url);
        let response = self
            .http
            .post(url)
            .header(header::USER_AGENT, user_agent)
            .json(&payload)
            .send()
            .await?;
        match response.status() {
            status if status.is_success() => Ok(response.json().await?),
            StatusCode::TOO_MANY_REQUESTS => Err(AppError::SourceBusy),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(AppError::SourceRefused(
                format!("status {}", response.status().as_u16()),
            )),
            status => Err(AppError::SourceStatus(status.as_u16())),
        }
    }

    fn identity(&self, client: Client) -> (Value, String) {
        let config = &self.config;
        // Parsing relies on English labels such as "Song" and "views".
        let (mut context, user_agent) = match client {
            Client::WebMusic => (
                json!({ "clientName": "WEB_REMIX", "clientVersion": config.web_client_version }),
                "Mozilla/5.0".to_string(),
            ),
            Client::AndroidMusic => {
                let version = &config.android_music_client_version;
                (
                    json!({
                        "clientName": "ANDROID_MUSIC",
                        "clientVersion": version,
                        "androidSdkVersion": 31,
                    }),
                    format!(
                        "com.google.android.apps.youtube.music/{version} (Linux; U; Android 12) gzip"
                    ),
                )
            }
            Client::Player => {
                let version = &config.player_client_version;
                (
                    json!({
                        "clientName": "ANDROID_VR",
                        "clientVersion": version,
                        "deviceMake": "Oculus",
                        "deviceModel": "Quest 3",
                        "osName": "Android",
                        "osVersion": "12L",
                        "androidSdkVersion": 32,
                    }),
                    format!("com.google.android.apps.youtube.vr.oculus/{version} (Linux; U; Android 12L) gzip"),
                )
            }
            Client::PlayerIos => (
                json!({
                    "clientName": "IOS",
                    "clientVersion": "19.45.4",
                    "deviceMake": "Apple",
                    "deviceModel": "iPhone16,2",
                    "osName": "iPhone",
                    "osVersion": "18.1.0.22B83",
                }),
                "com.google.ios.youtube/19.45.4 (iPhone16,2; U; CPU iOS 18_1_0 like Mac OS X;)".to_string(),
            ),
        };
        context["hl"] = json!("en");
        context["gl"] = json!(config.region);
        (context, user_agent)
    }
}
