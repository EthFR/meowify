//! Independently requested audio-feature estimates from ReccoBeats.
//!
//! The user supplies a ReccoBeats recording UUID, not a Spotify URI or
//! account identifier. No Spotify playback audio or listening data is sent.
//! ReccoBeats describes its analytical metrics as its own analysis; its
//! underlying catalogue metadata originates from Spotify and is not used here.
//!
//! https://reccobeats.com/docs/apis/get-track-audio-features
//! https://reccobeats.com/docs/documentation/terms-of-service

use serde::Deserialize;

pub const SOURCE: &str = "ReccoBeats";

/// Provider estimates. Missing and invalid measurements remain unavailable,
/// including zero-valued measurements only when the source actually sends zero.
#[derive(Clone, Debug, PartialEq)]
pub struct SongDna {
    pub recording_id: String,
    pub acousticness: Option<f32>,
    pub danceability: Option<f32>,
    pub energy: Option<f32>,
    pub instrumentalness: Option<f32>,
    pub liveness: Option<f32>,
    pub speechiness: Option<f32>,
    pub valence: Option<f32>,
    pub tempo: Option<f32>,
    pub loudness: Option<f32>,
    pub key: Option<i8>,
    pub mode: Option<i8>,
}

#[derive(Deserialize)]
struct AudioFeatures {
    id: Option<String>,
    acousticness: Option<f32>,
    danceability: Option<f32>,
    energy: Option<f32>,
    instrumentalness: Option<f32>,
    liveness: Option<f32>,
    speechiness: Option<f32>,
    valence: Option<f32>,
    tempo: Option<f32>,
    loudness: Option<f32>,
    key: Option<i8>,
    mode: Option<i8>,
}

/// Restricts lookups to provider recording UUIDs and prevents arbitrary paths
/// or Spotify identifiers from being forwarded to the provider.
pub fn is_recording_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// ReccoBeats' documented track audio features endpoint needs no API key.
/// Run this on the application's network runtime with its configured client.
pub async fn lookup(client: &reqwest::Client, id: &str) -> Result<SongDna, String> {
    let id = id.trim();
    if !is_recording_id(id) {
        return Err("Enter a ReccoBeats recording UUID.".into());
    }

    let response = client
        .get(format!(
            "https://api.reccobeats.com/v1/track/{id}/audio-features"
        ))
        .header(reqwest::header::ACCEPT, "application/json")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| "Could not reach ReccoBeats.".to_string())?;

    if response.url().scheme() != "https" || response.url().host_str() != Some("api.reccobeats.com")
    {
        return Err("ReccoBeats returned an unexpected response location.".into());
    }
    match response.status().as_u16() {
        200 => {}
        400 => return Err("ReccoBeats rejected this recording ID.".into()),
        404 => return Err("ReccoBeats has no measurements for this recording.".into()),
        429 => return Err("ReccoBeats is rate limiting requests. Try again later.".into()),
        _ => return Err("ReccoBeats could not provide audio features.".into()),
    }

    let features = response
        .json::<AudioFeatures>()
        .await
        .map_err(|_| "ReccoBeats returned an unreadable response.".to_string())?;
    normalize(id, features)
}

fn normalize(id: &str, data: AudioFeatures) -> Result<SongDna, String> {
    if data
        .id
        .as_ref()
        .is_some_and(|returned| !returned.eq_ignore_ascii_case(id))
    {
        return Err("ReccoBeats returned a different recording.".into());
    }

    let score = |value: Option<f32>| value.filter(|v| (0.0..=1.0).contains(v));
    let dna = SongDna {
        recording_id: id.to_ascii_lowercase(),
        acousticness: score(data.acousticness),
        danceability: score(data.danceability),
        energy: score(data.energy),
        instrumentalness: score(data.instrumentalness),
        liveness: score(data.liveness),
        speechiness: score(data.speechiness),
        valence: score(data.valence),
        tempo: data.tempo.filter(|v| v.is_finite() && *v > 0.0),
        loudness: data.loudness.filter(|v| v.is_finite()),
        key: data.key.filter(|v| (0..=11).contains(v)),
        mode: data.mode.filter(|v| matches!(*v, 0 | 1)),
    };

    if [
        dna.acousticness,
        dna.danceability,
        dna.energy,
        dna.instrumentalness,
        dna.liveness,
        dna.speechiness,
        dna.valence,
        dna.tempo,
        dna.loudness,
    ]
    .iter()
    .all(Option::is_none)
        && dna.key.is_none()
        && dna.mode.is_none()
    {
        return Err("ReccoBeats has no measurements for this recording.".into());
    }

    Ok(dna)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "aabbccdd-eeee-1234-5678-0123456789ab";

    fn parse(json: &str) -> Result<SongDna, String> {
        normalize(ID, serde_json::from_str(json).unwrap())
    }

    #[test]
    fn accepts_only_provider_uuid_shapes() {
        assert!(is_recording_id(ID));
        assert!(is_recording_id(&ID.to_ascii_uppercase()));
        for invalid in [
            "spotify:track:4cOdK2wGLETKBW3PvgPWqT",
            "4cOdK2wGLETKBW3PvgPWqT",
            "../other/path",
            "aabbccdd-eeee-1234-5678-0123456789ag",
            "",
        ] {
            assert!(!is_recording_id(invalid));
        }
    }

    #[test]
    fn missing_and_out_of_range_fields_are_not_invented() {
        let dna = parse(r#"{"energy":0.0,"tempo":120.0,"danceability":3.0,"key":-1}"#).unwrap();
        assert_eq!(dna.recording_id, ID);
        assert_eq!(dna.energy, Some(0.0));
        assert_eq!(dna.tempo, Some(120.0));
        assert_eq!(dna.danceability, None);
        assert_eq!(dna.valence, None);
        assert_eq!(dna.key, None);
    }

    #[test]
    fn rejects_empty_or_wrong_recording_responses() {
        assert!(parse("{}").is_err());
        assert!(parse(r#"{"tempo":-1,"energy":-1}"#).is_err());
        assert!(parse(r#"{"id":"different","energy":0.5}"#).is_err());
    }

    #[test]
    fn allows_reported_musical_key_and_mode() {
        let dna = parse(r#"{"key":0,"mode":1}"#).unwrap();
        assert_eq!(dna.key, Some(0));
        assert_eq!(dna.mode, Some(1));
    }
}
