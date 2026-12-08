//! Suggest songs from the user's prompt, then resolve them through Spotify.

use std::collections::HashSet;
use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use serde_json::json;

use crate::api::models::{Playlist, Track, TrackCount};
use crate::api::{ApiClient, ApiError};

pub(crate) const PROMPT_LIMIT: usize = 1_000;
const TRACK_LIMIT: usize = 20;
const NIM_API: &str = "https://integrate.api.nvidia.com/v1";
const NIM_MODEL: &str = "nvidia/nemotron-3.5-super-vl-120b-a12b";

#[derive(Deserialize)]
struct Plan {
    name: String,
    tracks: Vec<Suggestion>,
}

#[derive(Deserialize)]
struct Suggestion {
    title: String,
    artist: String,
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

#[derive(Debug)]
pub struct CreatedPlaylist {
    pub playlist: Playlist,
    pub add_error: Option<ApiError>,
}

pub(crate) async fn create(spotify: &ApiClient, prompt: &str) -> Result<CreatedPlaylist, ApiError> {
    let (name, uris) = tokio::time::timeout(Duration::from_secs(60), prepare(spotify, prompt))
        .await
        .map_err(|_| ApiError::AiPlaylist("Finding songs took too long. Try again."))??;
    let mut playlist = spotify.create_playlist(&name, false, "").await?;
    let add_error = match spotify.add_playlist_items(&playlist.id, &uris, None).await {
        Ok(snapshot) => {
            if snapshot.is_some() {
                playlist.snapshot_id = snapshot;
            }
            playlist.items_count = Some(TrackCount {
                total: uris.len() as u32,
            });
            None
        }
        Err(error) => Some(error),
    };
    Ok(CreatedPlaylist {
        playlist,
        add_error,
    })
}

async fn prepare(spotify: &ApiClient, prompt: &str) -> Result<(String, Vec<String>), ApiError> {
    let prompt = prompt.trim();
    if prompt.is_empty() || prompt.chars().count() > PROMPT_LIMIT {
        return Err(ApiError::AiPlaylist(
            "Enter a playlist prompt of up to 1,000 characters.",
        ));
    }
    let plan = suggest(&spotify.http_client()?, prompt).await?;
    let name: String = plan.name.trim().chars().take(100).collect();
    let name = if name.is_empty() {
        "AI playlist".to_owned()
    } else {
        name
    };
    let mut queries = HashSet::new();
    let suggestions = plan.tracks.into_iter().take(TRACK_LIMIT).filter(|song| {
        let title = normalized(&song.title);
        let artist = normalized(&song.artist);
        !title.is_empty() && !artist.is_empty() && queries.insert((title, artist))
    });
    let matches: Vec<_> = stream::iter(suggestions)
        .map(|song| async move {
            let title = song.title.replace('"', "");
            let artist = song.artist.replace('"', "");
            let query = format!("track:\"{title}\" artist:\"{artist}\"");
            let result = spotify.search(&query, &["track"]).await?;
            Ok::<_, ApiError>(result.tracks.and_then(|page| {
                page.items
                    .into_iter()
                    .find(|track| matches_song(track, &song))
                    .map(|track| track.uri)
            }))
        })
        .buffered(2)
        .try_collect()
        .await?;
    let mut seen = HashSet::new();
    let uris: Vec<_> = matches
        .into_iter()
        .flatten()
        .filter(|uri| seen.insert(uri.clone()))
        .collect();
    if uris.is_empty() {
        return Err(ApiError::AiPlaylist(
            "Spotify couldn't match any suggested songs. Try a different prompt.",
        ));
    }
    Ok((name, uris))
}

async fn suggest(client: &reqwest::Client, prompt: &str) -> Result<Plan, ApiError> {
    let groq = std::env::var("GROQ_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty());
    let nvidia = std::env::var("NVIDIA_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty());
    if let Some(key) = groq {
        match request_groq(client, key.trim(), prompt).await {
            Ok(plan) => return Ok(plan),
            Err(error) if nvidia.is_none() => return Err(error),
            Err(_) => {}
        }
    }
    if let Some(key) = nvidia {
        return request_plan(client, NIM_API, key.trim(), prompt).await;
    }
    Err(ApiError::AiPlaylist(
        "Set GROQ_API_KEY or NVIDIA_API_KEY before launching to use prompted playlists.",
    ))
}

async fn request_groq(client: &reqwest::Client, key: &str, prompt: &str) -> Result<Plan, ApiError> {
    let invalid =
        ApiError::AiPlaylist("Groq couldn't generate a playlist. Check your key and try again.");
    let response = client.post("https://api.groq.com/openai/v1/chat/completions")
        .bearer_auth(key)
        .timeout(Duration::from_secs(30))
        .json(&json!({
            "model": "llama-3.3-70b-versatile",
            "max_tokens": 2500,
            "messages": [
                {"role": "system", "content": "Return only JSON with a playlist name and tracks. Use the shape {\"name\":\"...\",\"tracks\":[{\"title\":\"...\",\"artist\":\"...\"}]}. Suggest up to 20 distinct real songs matching the prompt, with exact titles and one credited artist."},
                {"role": "user", "content": prompt}
            ],
            "response_format": {"type": "json_object"}
        }))
        .send().await.map_err(|_| invalid.clone())?
        .error_for_status().map_err(|_| invalid.clone())?;
    let completion: Completion = response.json().await.map_err(|_| invalid.clone())?;
    let content = completion
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .ok_or_else(|| invalid.clone())?;
    serde_json::from_str(&content).map_err(|_| invalid)
}

async fn request_plan(
    client: &reqwest::Client,
    base_url: &str,
    key: &str,
    prompt: &str,
) -> Result<Plan, ApiError> {
    let unavailable = ApiError::AiPlaylist("Couldn't reach NVIDIA NIM. Try again.");
    let mut response = client
        .post(format!("{base_url}/chat/completions"))
        .bearer_auth(key)
        .json(&json!({
            "model": NIM_MODEL,
            "max_tokens": 2500,
            "reasoning_effort": "none",
            "stream": false,
            "messages": [
                {
                    "role": "system",
                    "content": "Make a short playlist name and suggest real released songs for the user's prompt. Suggest up to 20 distinct songs in listening order. Give each song's exact title and one credited artist. Follow any requested song count up to 20. Use an empty track list if you cannot fulfill the prompt."
                },
                {"role": "user", "content": prompt}
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "playlist",
                    "strict": true,
                    "schema": {
                        "type": "object",
                        "properties": {
                            "name": {"type": "string"},
                            "tracks": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "title": {"type": "string"},
                                        "artist": {"type": "string"}
                                    },
                                    "required": ["title", "artist"],
                                    "additionalProperties": false
                                }
                            }
                        },
                        "required": ["name", "tracks"],
                        "additionalProperties": false
                    }
                }
            }
        }))
        .send()
        .await
        .map_err(|_| unavailable.clone())?;
    if response.status() == reqwest::StatusCode::ACCEPTED {
        let request_id = response
            .headers()
            .get("nvcf-reqid")
            .and_then(|value| value.to_str().ok())
            .filter(|id| {
                id.len() == 36
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
            })
            .ok_or(ApiError::AiPlaylist(
                "NVIDIA NIM didn't return a request ID. Try again.",
            ))?;
        let status_url = format!("{base_url}/status/{request_id}");
        while response.status() == reqwest::StatusCode::ACCEPTED {
            tokio::time::sleep(Duration::from_secs(1)).await;
            response = client
                .get(&status_url)
                .bearer_auth(key)
                .send()
                .await
                .map_err(|_| unavailable.clone())?;
        }
    }
    match response.status().as_u16() {
        200 => {}
        401 | 403 => {
            return Err(ApiError::AiPlaylist(
                "NVIDIA NIM denied access. Check NVIDIA_API_KEY and your model access.",
            ));
        }
        402 | 429 => {
            return Err(ApiError::AiPlaylist(
                "NVIDIA NIM's rate limit or quota was reached. Check your API usage.",
            ));
        }
        _ => {
            return Err(ApiError::AiPlaylist(
                "NVIDIA NIM couldn't generate a playlist. Try again.",
            ));
        }
    }
    let invalid =
        ApiError::AiPlaylist("NVIDIA NIM didn't return a playlist. Try a different prompt.");
    let completion: Completion = response.json().await.map_err(|_| invalid.clone())?;
    let content = completion
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .ok_or_else(|| invalid.clone())?;
    serde_json::from_str(&content).map_err(|_| invalid)
}

fn normalized(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn matches_song(track: &Track, song: &Suggestion) -> bool {
    !track.is_local
        && track.is_playable != Some(false)
        && track
            .uri
            .strip_prefix("spotify:track:")
            .is_some_and(|id| !id.is_empty())
        && normalized(&track.name) == normalized(&song.title)
        && track
            .artists
            .iter()
            .any(|artist| normalized(&artist.name) == normalized(&song.artist))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ArtistRef;

    #[tokio::test]
    async fn nim_request_parses_a_playlist_after_polling() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        const REQUEST_ID: &str = "01234567-89ab-cdef-0123-456789abcdef";
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for (method, path) in [
                ("POST", "/v1/chat/completions".to_string()),
                ("GET", format!("/v1/status/{REQUEST_ID}")),
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(socket.read_u8().await.unwrap());
                }
                let headers = String::from_utf8(headers).unwrap().to_ascii_lowercase();
                assert!(
                    headers
                        .starts_with(&format!("{} {path} http/1.1", method.to_ascii_lowercase()))
                );
                assert!(headers.contains("authorization: bearer test-only"));
                let reply = if method == "POST" {
                    let len = headers
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .unwrap()
                        .trim()
                        .parse()
                        .unwrap();
                    let mut body = vec![0; len];
                    socket.read_exact(&mut body).await.unwrap();
                    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(body["model"], NIM_MODEL);
                    assert_eq!(body["messages"][1]["content"], "A late-night drive");
                    assert_eq!(body["response_format"]["type"], "json_schema");
                    assert_eq!(body["reasoning_effort"], "none");
                    format!(
                        "HTTP/1.1 202 Accepted\r\nNVCF-REQID: {REQUEST_ID}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                } else {
                    let plan = json!({"name": "Night Drive", "tracks": [{"title": "Roads", "artist": "Portishead"}]});
                    let body = json!({"choices": [{"message": {"content": plan.to_string()}}]})
                        .to_string();
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                };
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let plan = request_plan(
            &client,
            &format!("http://{address}/v1"),
            "test-only",
            "A late-night drive",
        )
        .await
        .unwrap();
        assert_eq!(plan.name, "Night Drive");
        assert_eq!(plan.tracks[0].title, "Roads");
        server.await.unwrap();
    }

    #[test]
    fn spotify_match_requires_the_title_and_a_credited_artist() {
        let song = Suggestion {
            title: "Don't Stop Me Now".into(),
            artist: "Queen".into(),
        };
        let mut track = Track {
            name: "Don’t Stop Me Now".into(),
            uri: "spotify:track:example".into(),
            artists: vec![ArtistRef {
                name: "QUEEN".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(matches_song(&track, &song));
        track.is_playable = Some(false);
        assert!(!matches_song(&track, &song));
        track.is_playable = Some(true);
        track.artists[0].name = "A cover band".into();
        assert!(!matches_song(&track, &song));
    }
}
