use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use url::Url;

use crate::{
    errors::{AppError, AppResult},
    models::{AudioFormat, Container},
};

const FALLBACK_LIFETIME_SECS: u64 = 3600;

/// Reads the openly playable audio renditions from a `player` response.
///
/// Login and bot checks, DRM and signature-ciphered URLs are reported as
/// refusals. Working around them is deliberately out of scope.
pub fn audio_formats(response: &Value) -> AppResult<Vec<AudioFormat>> {
    let playability = &response["playabilityStatus"];
    let reason = || {
        playability["reason"]
            .as_str()
            .unwrap_or("no reason given")
            .to_string()
    };
    match playability["status"].as_str() {
        Some("OK") => {}
        Some("LOGIN_REQUIRED" | "AGE_CHECK_REQUIRED" | "AGE_VERIFICATION_REQUIRED") => {
            return Err(AppError::SourceRefused(reason()))
        }
        Some(_) => return Err(AppError::TrackUnavailable(reason())),
        None => return Err(AppError::SourceChanged("player status")),
    }

    let streaming = &response["streamingData"];
    let lifetime = number(&streaming["expiresInSeconds"]).unwrap_or(FALLBACK_LIFETIME_SECS);
    let mut audio: Vec<&Value> = streaming["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            f["mimeType"]
                .as_str()
                .is_some_and(|m| m.starts_with("audio/"))
        })
        .collect();
    if audio.is_empty() {
        return Err(AppError::TrackUnavailable("it has no audio stream".into()));
    }
    // Dubbed videos list several languages; keep the original one.
    if audio
        .iter()
        .any(|f| f["audioTrack"]["audioIsDefault"] == true)
    {
        audio.retain(|f| f["audioTrack"]["audioIsDefault"] == true);
    }

    let formats: Vec<_> = audio
        .into_iter()
        .filter(|f| f["drmFamilies"].is_null())
        .filter_map(|f| format(f, lifetime))
        .collect();
    if formats.is_empty() {
        return Err(AppError::SourceRefused("its streams are protected".into()));
    }
    Ok(formats)
}

fn format(value: &Value, lifetime: u64) -> Option<AudioFormat> {
    let url = value["url"].as_str()?;
    let mime_type = value["mimeType"].as_str()?;
    let container = match mime_type.split(';').next()? {
        "audio/mp4" => Container::Mp4,
        "audio/webm" => Container::Webm,
        _ => return None,
    };
    let expires_at = Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(key, _)| key == "expire")
        .and_then(|(_, at)| at.parse().ok())
        .unwrap_or_else(|| unix_now() + lifetime);
    Some(AudioFormat {
        url: url.into(),
        mime_type: mime_type.into(),
        container,
        bitrate: number(&value["bitrate"]).unwrap_or(0) as u32,
        content_length: number(&value["contentLength"]),
        duration_ms: number(&value["approxDurationMs"]),
        expires_at,
    })
}

/// InnerTube writes 64-bit numbers as strings.
fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn playable(formats: Value) -> Value {
        json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "expiresInSeconds": "21540", "adaptiveFormats": formats }
        })
    }

    #[test]
    fn reads_direct_audio_urls() {
        let formats = audio_formats(&playable(json!([
            { "mimeType": "video/mp4; codecs=\"avc1\"", "url": "https://x.googlevideo.com/v" },
            {
                "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 130000,
                "contentLength": "3400000", "approxDurationMs": "201000",
                "url": "https://x.googlevideo.com/a?expire=4102444800"
            },
        ])))
        .unwrap();
        assert_eq!(formats.len(), 1);
        assert_eq!(formats[0].expires_at, 4_102_444_800);
        assert_eq!(formats[0].content_length, Some(3_400_000));
    }

    #[test]
    fn keeps_only_the_original_language() {
        let format = |url: &str, default: bool| json!({ "mimeType": "audio/webm", "url": url, "audioTrack": { "audioIsDefault": default } });
        let formats = audio_formats(&playable(json!([
            format("https://x.googlevideo.com/dub", false),
            format("https://x.googlevideo.com/original", true),
        ])))
        .unwrap();
        assert_eq!(formats.len(), 1);
        assert!(formats[0].url.ends_with("original"));
    }

    #[test]
    fn reports_refusals_instead_of_working_around_them() {
        let login =
            json!({ "playabilityStatus": { "status": "LOGIN_REQUIRED", "reason": "Sign in" } });
        assert!(matches!(
            audio_formats(&login),
            Err(AppError::SourceRefused(_))
        ));

        let gone = json!({ "playabilityStatus": { "status": "ERROR", "reason": "Removed" } });
        assert!(matches!(
            audio_formats(&gone),
            Err(AppError::TrackUnavailable(_))
        ));

        let ciphered = playable(json!([{ "mimeType": "audio/mp4", "signatureCipher": "s=x" }]));
        assert!(matches!(
            audio_formats(&ciphered),
            Err(AppError::SourceRefused(_))
        ));

        let drm = playable(json!([
            { "mimeType": "audio/mp4", "url": "https://x.googlevideo.com/", "drmFamilies": ["WIDEVINE"] }
        ]));
        assert!(matches!(
            audio_formats(&drm),
            Err(AppError::SourceRefused(_))
        ));

        assert!(matches!(
            audio_formats(&json!({})),
            Err(AppError::SourceChanged(_))
        ));
    }
}
