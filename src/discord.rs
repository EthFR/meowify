//! Rich Presence over the local Discord desktop connection.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use discord_rich_presence::activity::{
    Activity, ActivityType, Assets, StatusDisplayType, Timestamps,
};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

use crate::app::NowPlaying;

const RETRY_INTERVAL: Duration = Duration::from_secs(15);
const SEEK_TOLERANCE_MS: u64 = 2_000;
const SPOTIFAST_APPLICATION_ID: &str = "1578580164218986577";

pub(crate) struct Presence {
    client_id: String,
    published: Option<Playback>,
    updates: Option<Sender<Option<Playback>>>,
}

impl Presence {
    pub(crate) fn application_id(&self) -> &str {
        &self.client_id
    }

    pub(crate) fn from_env() -> Option<Self> {
        let client_id = match std::env::var("DISCORD_CLIENT_ID") {
            Ok(value) => value,
            Err(std::env::VarError::NotPresent) => SPOTIFAST_APPLICATION_ID.to_owned(),
            Err(std::env::VarError::NotUnicode(_)) => return None,
        };
        let client_id = client_id.trim();
        if !client_id.bytes().all(|byte| byte.is_ascii_digit())
            || client_id.parse::<u64>().ok()? == 0
        {
            return None;
        }
        Some(Self {
            client_id: client_id.to_owned(),
            published: None,
            updates: None,
        })
    }

    pub(crate) fn update(&mut self, now: Option<NowPlaying>) {
        let playback = now.and_then(Playback::from_now_playing);
        let changed = match (&self.published, &playback) {
            (Some(previous), Some(current)) => previous.changed(current),
            (None, None) => false,
            _ => true,
        };
        if !changed {
            return;
        }

        if self.updates.is_none() && playback.is_some() {
            let (tx, rx) = mpsc::channel();
            let client_id = self.client_id.clone();
            if let Err(error) = std::thread::Builder::new()
                .name("discord-presence".into())
                .spawn(move || share(&client_id, rx))
            {
                log::warn!("Could not start Discord Rich Presence: {error}");
                self.published = playback;
                return;
            }
            self.updates = Some(tx);
        }

        if let Some(updates) = &self.updates
            && updates.send(playback.clone()).is_err()
        {
            self.updates = None;
        }
        self.published = playback;
    }
}

#[derive(Clone)]
struct Playback {
    uri: String,
    title: String,
    artist: String,
    album: String,
    artwork: Option<String>,
    start_ms: u64,
    duration_ms: u32,
}

impl Playback {
    fn from_now_playing(now: NowPlaying) -> Option<Self> {
        if !now.playing || now.loading || now.title.trim().is_empty() {
            return None;
        }
        let unix_ms = u64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_millis(),
        )
        .ok()?;
        Some(Self {
            uri: now.uri,
            title: now.title,
            artist: now.subtitle,
            album: now.album_name,
            artwork: now.art_url.filter(|url| url.starts_with("https://")),
            start_ms: unix_ms.saturating_sub(u64::from(now.position_ms)),
            duration_ms: now.duration_ms,
        })
    }

    fn changed(&self, current: &Self) -> bool {
        self.uri != current.uri
            || self.title != current.title
            || self.artist != current.artist
            || self.album != current.album
            || self.artwork != current.artwork
            || self.duration_ms != current.duration_ms
            || self.start_ms.abs_diff(current.start_ms) >= SEEK_TOLERANCE_MS
    }

    fn activity(&self) -> Activity<'_> {
        let mut activity = Activity::new()
            .name("Spotifast")
            .activity_type(ActivityType::Listening)
            .status_display_type(StatusDisplayType::Name)
            .details(activity_text(&self.title));
        if !self.artist.trim().is_empty() {
            activity = activity.state(activity_text(&self.artist));
        }
        if self.duration_ms > 0 {
            // Desktop RPC accepts Unix seconds and converts them for display.
            let start = self.start_ms / 1_000;
            let end = (self.start_ms + u64::from(self.duration_ms)).div_ceil(1_000);
            activity = activity.timestamps(Timestamps::new().start(start as i64).end(end as i64));
        }
        if let Some(artwork) = &self.artwork {
            let mut assets = Assets::new().large_image(artwork.as_str());
            if !self.album.trim().is_empty() {
                assets = assets.large_text(activity_text(&self.album));
            }
            activity = activity.assets(assets);
        }
        activity
    }
}

fn activity_text(text: &str) -> &str {
    let text = text.trim();
    &text[..text.floor_char_boundary(128)]
}

fn share(client_id: &str, updates: Receiver<Option<Playback>>) {
    let mut connection = None;
    let mut playback = None;
    loop {
        let next = if playback.is_some() {
            updates.recv_timeout(RETRY_INTERVAL)
        } else {
            updates.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match next {
            Ok(next) => playback = updates.try_iter().last().unwrap_or(next),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if connection.is_none() && playback.is_some() {
            let mut client = DiscordIpcClient::new(client_id);
            if client.connect().is_ok() {
                connection = Some(client);
            }
        }
        if let Some(client) = &mut connection {
            let sent = match &playback {
                Some(current) => client.set_activity(current.activity()),
                None => client.clear_activity(),
            };
            if sent.is_err() || client.recv().is_err() || playback.is_none() {
                // Closing the pipe also clears this client's activity in Discord.
                connection = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playback() -> Playback {
        Playback {
            uri: "spotify:track:track".into(),
            title: "Track".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            artwork: Some("https://i.scdn.co/image/artwork".into()),
            start_ms: 1_700_000_000_250,
            duration_ms: 210_000,
        }
    }

    #[test]
    fn listening_activity_includes_track_artwork_and_playback_window() {
        let track = playback();
        let activity = serde_json::to_value(track.activity()).unwrap();
        assert_eq!(activity["type"], 2);
        assert_eq!(activity["name"], "Spotifast");
        assert_eq!(activity["details"], "Track");
        assert_eq!(activity["state"], "Artist");
        assert_eq!(activity["assets"]["large_image"], track.artwork.unwrap());
        assert_eq!(activity["timestamps"]["start"], 1_700_000_000i64);
        assert_eq!(activity["timestamps"]["end"], 1_700_000_211i64);
    }

    #[test]
    fn a_seek_updates_the_timer_without_republishing_on_ordinary_position_jitter() {
        let previous = playback();
        let mut current = previous.clone();
        current.start_ms += 250;
        assert!(!previous.changed(&current));
        current.start_ms -= 5_000;
        assert!(previous.changed(&current));
        current.start_ms = previous.start_ms;
        current.uri = "spotify:track:next".into();
        assert!(previous.changed(&current));
    }
}
