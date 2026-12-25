use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsLine {
    /// Present on every line when the lyrics are synced, on none otherwise.
    pub start_ms: Option<u64>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Lyrics {
    pub synced: bool,
    pub source: String,
    pub lines: Vec<LyricsLine>,
}
