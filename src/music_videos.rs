//! Independent music-video discovery through the documented YouTube Data API.
//! Callers supply a manually entered query. Search results open externally;
//! this module does not obtain media streams or control Spotify playback.

use serde::Deserialize;

use crate::http::Http;

const API_KEY_ENV: &str = "MEOWIFY_YOUTUBE_API_KEY";
const MAX_QUERY_CHARS: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoResult {
    pub title: String,
    pub channel: String,
    pub watch_url: String,
}

fn key() -> Option<String> {
    std::env::var(API_KEY_ENV)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

pub fn configured() -> bool {
    key().is_some()
}

fn valid_query(query: &str) -> Option<&str> {
    let query = query.trim();
    (!query.is_empty() && query.chars().count() <= MAX_QUERY_CHARS).then_some(query)
}

/// A keyless alternative: open a normal YouTube search page. This does not
/// claim to have found or verified any particular music video.
pub fn search_url(query: &str) -> Option<String> {
    let mut url = reqwest::Url::parse("https://www.youtube.com/results").ok()?;
    url.query_pairs_mut()
        .append_pair("search_query", valid_query(query)?);
    Some(url.to_string())
}

/// Find candidate music videos by a manually entered search term. Results
/// preserve the provider's ranking and make no claim of artist verification.
pub async fn search(http: &Http, query: &str) -> Result<Vec<VideoResult>, String> {
    let query = valid_query(query).ok_or("Enter a search of 1 to 200 characters.")?;
    let key = key().ok_or("Set MEOWIFY_YOUTUBE_API_KEY to search inside Meowify.")?;
    let client = http
        .client()
        .map_err(|_| "Could not create the network connection.".to_string())?;
    let response = client
        .get("https://www.googleapis.com/youtube/v3/search")
        .query(&[
            ("part", "snippet"),
            ("type", "video"),
            ("videoCategoryId", "10"),
            ("maxResults", "10"),
            ("q", query),
            ("key", key.trim()),
        ])
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| "Could not reach YouTube. Check your connection and try again.".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "YouTube returned HTTP {}. Check your API key or try again later.",
            response.status().as_u16()
        ));
    }
    let page: SearchPage = response
        .json()
        .await
        .map_err(|_| "YouTube returned an unreadable response.".to_string())?;
    Ok(page.into_results())
}

#[derive(Deserialize)]
struct SearchPage {
    #[serde(default)]
    items: Vec<SearchItem>,
}

#[derive(Deserialize)]
struct SearchItem {
    id: SearchId,
    snippet: SearchSnippet,
}

#[derive(Deserialize)]
struct SearchId {
    #[serde(rename = "videoId")]
    video_id: Option<String>,
}

#[derive(Deserialize)]
struct SearchSnippet {
    title: String,
    #[serde(rename = "channelTitle")]
    channel: String,
}

impl SearchPage {
    fn into_results(self) -> Vec<VideoResult> {
        let mut seen = std::collections::HashSet::new();
        self.items
            .into_iter()
            .filter_map(|item| {
                let id = item.id.video_id?;
                // Accept only canonical YouTube identifiers, not an external
                // link supplied by the API or arbitrary query parameters.
                if id.len() != 11
                    || !id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
                    || !seen.insert(id.clone())
                {
                    return None;
                }
                Some(VideoResult {
                    title: item.snippet.title,
                    channel: item.snippet.channel,
                    watch_url: format!("https://www.youtube.com/watch?v={id}"),
                })
            })
            .take(10)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_search_encodes_manual_input() {
        let url = reqwest::Url::parse(&search_url("  artist & song #1 🎶 ").unwrap()).unwrap();
        assert_eq!(url.host_str(), Some("www.youtube.com"));
        assert_eq!(url.path(), "/results");
        assert_eq!(
            url.query_pairs().into_owned().collect::<Vec<_>>(),
            vec![(
                "search_query".to_string(),
                "artist & song #1 🎶".to_string()
            )]
        );
        assert!(url.fragment().is_none());
        assert!(search_url("   ").is_none());
        assert!(search_url(&"a".repeat(MAX_QUERY_CHARS + 1)).is_none());
    }

    #[test]
    fn parses_candidates_without_claiming_verification() {
        let page: SearchPage = serde_json::from_value(serde_json::json!({
            "items": [
                {"id": {"videoId": "abcdeFG12_-"}, "snippet": {"title": "Song", "channelTitle": "Artist"}},
                {"id": {"videoId": "abcdeFG12_-"}, "snippet": {"title": "Duplicate", "channelTitle": "Artist"}},
                {"id": {"videoId": "example.com"}, "snippet": {"title": "Invalid ID", "channelTitle": "Other"}},
                {"id": {"channelId": "other"}, "snippet": {"title": "Not a video", "channelTitle": "Other"}}
            ]
        }))
        .unwrap();
        assert_eq!(
            page.into_results(),
            vec![VideoResult {
                title: "Song".into(),
                channel: "Artist".into(),
                watch_url: "https://www.youtube.com/watch?v=abcdeFG12_-".into(),
            }]
        );
    }
}
