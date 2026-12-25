use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low,
    Medium,
    #[default]
    High,
}

/// AAC in MP4 is the default because every desktop webview can decode it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Container {
    #[default]
    Mp4,
    Webm,
}

/// One upstream rendition. Never serialized: the URL stays on the server.
#[derive(Debug, Clone)]
pub struct AudioFormat {
    pub url: String,
    pub mime_type: String,
    pub container: Container,
    pub bitrate: u32,
    pub content_length: Option<u64>,
    pub duration_ms: Option<u64>,
    /// Unix seconds.
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    pub track_id: String,
    /// Path on this server that serves the audio, with range support.
    pub url: String,
    pub mime_type: String,
    pub bitrate: u32,
    pub content_length: Option<u64>,
    pub duration_ms: Option<u64>,
    pub expires_at: u64,
}
