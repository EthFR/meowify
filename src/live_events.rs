//! Live music events from Ticketmaster's Discovery API.

use serde::Deserialize;

use crate::http::Http;
use crate::model::Loadable;

pub struct State {
    pub query: String,
    pub serial: u64,
    pub source: Source,
    pub results: Loadable<EventPage>,
}

impl Default for State {
    fn default() -> Self {
        let source = if std::env::var("TICKETMASTER_API_KEY").is_err()
            && std::env::var("SEATGEEK_CLIENT_ID").is_ok()
        {
            Source::SeatGeek
        } else {
            Source::Ticketmaster
        };
        Self {
            query: String::new(),
            serial: 0,
            source,
            results: Loadable::NotLoaded,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Ticketmaster,
    SeatGeek,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EventPage {
    #[serde(rename = "_embedded", default)]
    pub embedded: EmbeddedEvents,
    pub page: PageInfo,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct EmbeddedEvents {
    #[serde(default)]
    pub events: Vec<LiveEvent>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PageInfo {
    pub number: u32,
    #[serde(rename = "totalPages")]
    pub total_pages: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LiveEvent {
    pub name: String,
    pub url: Option<String>,
    pub dates: EventDates,
    #[serde(rename = "_embedded", default)]
    pub embedded: EventDetails,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct EventDetails {
    #[serde(default)]
    pub venues: Vec<Venue>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Venue {
    pub name: String,
    pub city: Option<Place>,
    pub state: Option<Place>,
    pub country: Option<Place>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Place {
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EventDates {
    pub start: EventStart,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EventStart {
    #[serde(rename = "localDate")]
    pub date: Option<String>,
    #[serde(rename = "localTime")]
    pub time: Option<String>,
}

pub async fn search(
    http: &Http,
    source: Source,
    query: &str,
    page: u32,
) -> Result<EventPage, String> {
    if source == Source::SeatGeek {
        return search_seatgeek(http, query, page).await;
    }
    let key = std::env::var("TICKETMASTER_API_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            "Set TICKETMASTER_API_KEY and restart Meowify to search events.".to_string()
        })?;
    let client = http
        .client()
        .map_err(|_| "Could not create the network connection.".to_string())?;
    let page_text = page.to_string();
    let mut request = client
        .get("https://app.ticketmaster.com/discovery/v2/events.json")
        .query(&[
            ("apikey", key.as_str()),
            ("classificationName", "music"),
            ("sort", "date,asc"),
            ("size", "30"),
            ("page", page_text.as_str()),
        ]);
    if !query.is_empty() {
        request = request.query(&[("keyword", query)]);
    }
    let response = request
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| {
            "Could not reach Ticketmaster. Check your connection and try again.".to_string()
        })?;
    if !response.status().is_success() {
        return Err(format!(
            "Ticketmaster returned HTTP {}. Check your API key or try again later.",
            response.status().as_u16()
        ));
    }
    response
        .json()
        .await
        .map_err(|_| "Ticketmaster returned an unreadable response.".to_string())
}

#[derive(Deserialize)]
struct SeatGeekPage {
    events: Vec<SeatGeekEvent>,
    meta: SeatGeekMeta,
}

#[derive(Deserialize)]
struct SeatGeekMeta {
    total: u32,
    per_page: u32,
}

#[derive(Deserialize)]
struct SeatGeekEvent {
    title: String,
    url: Option<String>,
    datetime_local: Option<String>,
    #[serde(default)]
    time_tbd: bool,
    #[serde(default)]
    date_tbd: bool,
    venue: Option<SeatGeekVenue>,
}

#[derive(Deserialize)]
struct SeatGeekVenue {
    name: String,
    city: Option<String>,
    state: Option<String>,
    country: Option<String>,
}

async fn search_seatgeek(http: &Http, query: &str, page: u32) -> Result<EventPage, String> {
    let key = std::env::var("SEATGEEK_CLIENT_ID")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            "Set SEATGEEK_CLIENT_ID and restart Meowify to search SeatGeek.".to_string()
        })?;
    let client = http
        .client()
        .map_err(|_| "Could not create the network connection.".to_string())?;
    let page_number = (page + 1).to_string();
    let today = jiff::Timestamp::now().to_string();
    let mut request = client.get("https://api.seatgeek.com/2/events").query(&[
        ("client_id", key.as_str()),
        ("taxonomies.name", "concert"),
        ("sort", "datetime_utc.asc"),
        ("per_page", "30"),
        ("page", page_number.as_str()),
        ("datetime_utc.gte", &today[..10]),
    ]);
    if !query.is_empty() {
        request = request.query(&[("q", query)]);
    }
    let response = request
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|_| {
            "Could not reach SeatGeek. Check your connection and try again.".to_string()
        })?;
    if !response.status().is_success() {
        return Err(format!(
            "SeatGeek returned HTTP {}. Check your client ID or try again later.",
            response.status().as_u16()
        ));
    }
    let result: SeatGeekPage = response
        .json()
        .await
        .map_err(|_| "SeatGeek returned an unreadable response.".to_string())?;
    let total_pages = if result.meta.per_page == 0 {
        0
    } else {
        result.meta.total.div_ceil(result.meta.per_page)
    };
    let events = result
        .events
        .into_iter()
        .map(|event| {
            let (date, time) = event
                .datetime_local
                .as_deref()
                .and_then(|value| value.split_once('T'))
                .unwrap_or(("", ""));
            let date = (!date.is_empty() && !event.date_tbd).then(|| date.to_string());
            let time = (!time.is_empty() && !event.time_tbd).then(|| time.to_string());
            let venues = event
                .venue
                .into_iter()
                .map(|venue| Venue {
                    name: venue.name,
                    city: venue.city.map(|name| Place { name }),
                    state: venue.state.map(|name| Place { name }),
                    country: venue.country.map(|name| Place { name }),
                })
                .collect();
            LiveEvent {
                name: event.title,
                url: event.url,
                dates: EventDates {
                    start: EventStart { date, time },
                },
                embedded: EventDetails { venues },
            }
        })
        .collect();
    Ok(EventPage {
        embedded: EmbeddedEvents { events },
        page: PageInfo {
            number: page,
            total_pages,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_music_events_and_empty_pages() {
        let page: EventPage = serde_json::from_str(r#"{"_embedded":{"events":[{"name":"Concert","url":"https://example.com","dates":{"start":{"localDate":"2027-05-01"}},"_embedded":{"venues":[{"name":"Hall","city":{"name":"Chicago"}}]}}]},"page":{"number":0,"totalPages":2}}"#).unwrap();
        assert_eq!(
            page.embedded.events[0].embedded.venues[0]
                .city
                .as_ref()
                .unwrap()
                .name,
            "Chicago"
        );
        assert_eq!(page.page.total_pages, 2);
        let empty: EventPage =
            serde_json::from_str(r#"{"page":{"number":0,"totalPages":0}}"#).unwrap();
        assert!(empty.embedded.events.is_empty());
    }

    #[test]
    fn parses_seatgeek_results_and_unknown_times() {
        let page: SeatGeekPage = serde_json::from_str(r#"{"events":[{"title":"Show","url":"https://seatgeek.com/event","datetime_local":"2027-06-01T03:30:00","time_tbd":true,"venue":{"name":"Hall","city":"Chicago","state":"IL","country":"US"}}],"meta":{"total":45,"per_page":30}}"#).unwrap();
        assert_eq!(page.events[0].title, "Show");
        assert!(page.events[0].time_tbd);
        assert_eq!(
            page.events[0].venue.as_ref().unwrap().city.as_deref(),
            Some("Chicago")
        );
        assert_eq!(page.meta.total.div_ceil(page.meta.per_page), 2);
    }
}
