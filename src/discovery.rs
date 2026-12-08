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

/// Original Meowify mixes use only tracks returned by Spotify's own catalogue.
/// The independently searched external providers below never feed this cache.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GeneratedMixes {
    pub daily: Option<GeneratedMix>,
    pub weekly: Option<GeneratedMix>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GeneratedMix {
    pub period: i64,
    pub tracks: Vec<crate::api::models::Track>,
}

impl GeneratedMixes {
    /// UTC day and Monday-based week. Repeated refreshes do not replace a mix.
    pub fn update(&mut self, tracks: &[crate::api::models::Track], seconds: i64) -> bool {
        let day = seconds.div_euclid(86_400);
        let week = (day + 3).div_euclid(7);
        let mut seen = std::collections::HashSet::new();
        let pool: Vec<_> = tracks
            .iter()
            .filter(|track| {
                track.uri.starts_with("spotify:track:")
                    && !track.is_local
                    && track.is_playable != Some(false)
                    && seen.insert(track.uri.as_str())
            })
            .cloned()
            .collect();
        if pool.is_empty() {
            return false;
        }
        let mut changed = false;
        for (slot, period, offset, limit) in [
            (&mut self.daily, day, day, 10),
            (&mut self.weekly, week, week + 7, 20),
        ] {
            if slot
                .as_ref()
                .is_some_and(|mix| mix.period >= period && !mix.tracks.is_empty())
            {
                continue;
            }
            let start = offset.rem_euclid(pool.len() as i64) as usize;
            let tracks = pool
                .iter()
                .cycle()
                .skip(start)
                .take(limit.min(pool.len()))
                .cloned()
                .collect();
            *slot = Some(GeneratedMix { period, tracks });
            changed = true;
        }
        changed
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    LastFmArtist,
    LastFmGenre,
    MusicBrainz,
    ListenBrainz,
    Deezer,
    ReccoBeats,
}

impl Source {
    pub const ALL: [Self; 6] = [
        Self::LastFmArtist,
        Self::LastFmGenre,
        Self::MusicBrainz,
        Self::ListenBrainz,
        Self::Deezer,
        Self::ReccoBeats,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::LastFmArtist => "Last.fm artist picks",
            Self::LastFmGenre => "Last.fm genre picks",
            Self::MusicBrainz => "MusicBrainz recordings",
            Self::ListenBrainz => "ListenBrainz recommendations",
            Self::Deezer => "Deezer search",
            Self::ReccoBeats => "ReccoBeats recommendations",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::LastFmArtist => "Artist name",
            Self::LastFmGenre => "Genre or tag",
            Self::MusicBrainz => "Recording or artist",
            Self::ListenBrainz => "Your ListenBrainz username",
            Self::Deezer => "Song or artist",
            Self::ReccoBeats => "ReccoBeats recording UUID",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryItem {
    pub title: String,
    pub artist: String,
    pub url: String,
}

fn string(value: &serde_json::Value, path: &str) -> Option<String> {
    value
        .pointer(path)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(250).collect())
}
fn uuid(id: &str) -> bool {
    crate::song_dna::is_recording_id(id)
}

async fn json(request: reqwest::RequestBuilder, host: &str) -> Result<serde_json::Value, String> {
    let response = request
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| "Provider connection failed.".to_string())?;
    if response.url().scheme() != "https" || response.url().host_str() != Some(host) {
        return Err("Unexpected provider response location.".into());
    }
    if response.status().as_u16() == 204 {
        return Ok(serde_json::Value::Null);
    }
    if !response.status().is_success() {
        return Err(format!(
            "Provider returned HTTP {}.",
            response.status().as_u16()
        ));
    }
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|_| "Unreadable provider response.".to_string())?;
    if body.get("error").is_some() {
        return Err("Provider rejected the request. Check credentials or try again later.".into());
    }
    Ok(body)
}

fn safe_url(url: &str, host: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    (parsed.scheme() == "https"
        && parsed.host_str() == Some(host)
        && parsed.username().is_empty()
        && parsed.password().is_none())
    .then(|| parsed.to_string())
}

fn musicbrainz_item(row: &serde_json::Value) -> Option<DiscoveryItem> {
    let id = string(row, "/id")?;
    if !uuid(&id) {
        return None;
    }
    Some(DiscoveryItem {
        title: string(row, "/title")?,
        artist: row
            .get("artist-credit")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| string(v, "/name"))
            .collect::<Vec<_>>()
            .join(", "),
        url: format!("https://musicbrainz.org/recording/{id}"),
    })
}

// Serialize MusicBrainz reads and leave a full second between requests.
static MB_LIMIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
async fn mb_json(request: reqwest::RequestBuilder) -> Result<serde_json::Value, String> {
    let _permit = MB_LIMIT.lock().await;
    let result = json(
        request.header(
            reqwest::header::USER_AGENT,
            "Meowify/1.0 (https://github.com/EthFR/meowify)",
        ),
        "musicbrainz.org",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    result
}

pub async fn search(
    http: &crate::http::Http,
    source: Source,
    query: &str,
) -> Result<Vec<DiscoveryItem>, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("Enter a search of 1–200 characters.".into());
    }
    let client = http.client()?;
    let items: Vec<DiscoveryItem> = match source {
        Source::LastFmArtist | Source::LastFmGenre => {
            let key = std::env::var("LASTFM_API_KEY")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .ok_or("Set LASTFM_API_KEY before launching Meowify.")?;
            let (method, param, pointer) = if source == Source::LastFmArtist {
                ("artist.gettoptracks", "artist", "/toptracks/track")
            } else {
                ("tag.gettoptracks", "tag", "/tracks/track")
            };
            let body = json(
                client.get("https://ws.audioscrobbler.com/2.0/").query(&[
                    ("method", method),
                    (param, query),
                    ("api_key", key.trim()),
                    ("format", "json"),
                    ("limit", "20"),
                ]),
                "ws.audioscrobbler.com",
            )
            .await?;
            body.pointer(pointer)
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|row| {
                    Some(DiscoveryItem {
                        title: string(row, "/name")?,
                        artist: string(row, "/artist/name").unwrap_or_default(),
                        url: safe_url(&string(row, "/url")?, "www.last.fm")?,
                    })
                })
                .collect()
        }
        Source::MusicBrainz => {
            let body = mb_json(
                client
                    .get("https://musicbrainz.org/ws/2/recording")
                    .query(&[("query", query), ("fmt", "json"), ("limit", "20")]),
            )
            .await?;
            body.get("recordings")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(musicbrainz_item)
                .collect()
        }
        Source::ListenBrainz => {
            let mut url =
                reqwest::Url::parse("https://api.listenbrainz.org/1/cf/recommendation/user/")
                    .map_err(|_| "Invalid provider URL.")?;
            url.path_segments_mut()
                .map_err(|_| "Invalid provider URL.")?
                .pop_if_empty()
                .push(query)
                .push("recording");
            let body = json(
                client.get(url).query(&[("count", "8")]),
                "api.listenbrainz.org",
            )
            .await?;
            let mut items = Vec::new();
            for id in body
                .pointer("/payload/mbids")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|row| string(row, "/recording_mbid"))
                .filter(|id| uuid(id))
                .take(8)
            {
                let link = format!("https://musicbrainz.org/recording/{id}");
                // Resolve a bounded number of independent recording identifiers.
                if let Ok(row) = mb_json(
                    client
                        .get(format!("https://musicbrainz.org/ws/2/recording/{id}"))
                        .query(&[("fmt", "json"), ("inc", "artist-credits")]),
                )
                .await
                {
                    if let Some(item) = musicbrainz_item(&row) {
                        items.push(item);
                        continue;
                    }
                }
                items.push(DiscoveryItem {
                    title: format!("Recording {id}"),
                    artist: "ListenBrainz".into(),
                    url: link,
                });
            }
            items
        }
        Source::Deezer => {
            let body = json(
                client
                    .get("https://api.deezer.com/search")
                    .query(&[("q", query), ("limit", "20")]),
                "api.deezer.com",
            )
            .await?;
            body.get("data")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|row| {
                    let id = row.get("id")?.as_u64()?;
                    Some(DiscoveryItem {
                        title: string(row, "/title")?,
                        artist: string(row, "/artist/name").unwrap_or_default(),
                        url: format!("https://www.deezer.com/track/{id}"),
                    })
                })
                .collect()
        }
        Source::ReccoBeats => {
            if !uuid(query) {
                return Err("Enter a ReccoBeats recording UUID, not a Spotify ID.".into());
            }
            let body = json(
                client
                    .get("https://api.reccobeats.com/v1/track/recommendation")
                    .query(&[("seeds", query), ("size", "20")]),
                "api.reccobeats.com",
            )
            .await?;
            body.get("content")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|row| {
                    let id = string(row, "/id")?;
                    if !uuid(&id) || id == query {
                        return None;
                    }
                    // Use a provider-returned catalogue link only, not a Spotify API request.
                    let href = string(row, "/href")?;
                    let url = safe_url(&href, "open.spotify.com")?;
                    Some(DiscoveryItem {
                        title: string(row, "/trackTitle")
                            .or_else(|| string(row, "/title"))
                            .unwrap_or_else(|| format!("Recording {id}")),
                        artist: string(row, "/artists/0/name").unwrap_or_default(),
                        url,
                    })
                })
                .collect()
        }
    };
    let mut seen = std::collections::HashSet::new();
    Ok(items
        .into_iter()
        .filter(|item| seen.insert(item.url.clone()))
        .take(20)
        .collect())
}

#[cfg(test)]
mod generated_tests {
    use super::*;
    #[test]
    fn mixes_rotate_once_each_period_and_ignore_duplicates() {
        let tracks: Vec<_> = (0..20)
            .map(|i| crate::api::models::Track {
                uri: format!("spotify:track:{i}"),
                ..Default::default()
            })
            .collect();
        let mut mixes = GeneratedMixes::default();
        assert!(mixes.update(&tracks, 86400 * 4));
        let first = mixes.clone();
        assert!(!mixes.update(&tracks, 86400 * 4 + 42));
        assert!(mixes.update(&tracks, 86400 * 5));
        assert_eq!(mixes.weekly, first.weekly);
        assert_ne!(mixes.daily, first.daily);
        assert_eq!(mixes.daily.as_ref().unwrap().tracks.len(), 10);
        assert_eq!(mixes.weekly.as_ref().unwrap().tracks.len(), 20);
        assert_eq!(
            serde_json::from_str::<GeneratedMixes>(&serde_json::to_string(&mixes).unwrap())
                .unwrap(),
            mixes
        );
    }
    #[test]
    fn only_provider_owned_https_links() {
        assert!(safe_url("https://www.last.fm/music/test", "www.last.fm").is_some());
        assert!(safe_url("https://www.last.fm.evil.test/music/test", "www.last.fm").is_none());
    }
}
