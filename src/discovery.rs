//! Opt-in discovery through ReccoBeats. Spotify remains the playback catalog.
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize)]
struct Recommendations {
    #[serde(default)]
    content: Vec<Candidate>,
}

#[derive(Deserialize)]
struct Candidate {
    #[serde(default)]
    href: String,
}

fn spotify_id(value: &str) -> Option<&str> {
    let id = value
        .strip_prefix("spotify:track:")
        .or_else(|| value.strip_prefix("https://open.spotify.com/track/"))?;
    (id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(id)
}

pub async fn reccobeats(client: &reqwest::Client, seed: &str) -> Vec<String> {
    let Some(seed) = spotify_id(seed) else {
        return Vec::new();
    };
    let response = client
        .get("https://api.reccobeats.com/v1/track/recommendation")
        .query(&[("seeds", seed), ("size", "20")])
        .timeout(Duration::from_secs(8))
        .send()
        .await;
    let Ok(response) = response else {
        return Vec::new();
    };
    let Ok(response) = response.error_for_status() else {
        return Vec::new();
    };
    let Ok(body) = response.json::<Recommendations>().await else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for candidate in body.content {
        if let Some(id) = spotify_id(&candidate.href) {
            if id != seed && !ids.iter().any(|existing| existing == id) {
                ids.push(id.to_owned());
            }
        }
        if ids.len() == 8 {
            break;
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::spotify_id;

    #[test]
    fn accepts_only_spotify_track_ids() {
        let id = "0VjIjW4GlUZAMYd2vXMi3b";
        assert_eq!(spotify_id(&format!("spotify:track:{id}")), Some(id));
        assert_eq!(
            spotify_id(&format!("https://open.spotify.com/track/{id}")),
            Some(id)
        );
        assert_eq!(
            spotify_id("https://bad.example/track/0VjIjW4GlUZAMYd2vXMi3b"),
            None
        );
        assert_eq!(spotify_id("spotify:track:../../bad"), None);
    }
}
