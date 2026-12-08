//! Add suggestions to shuffle without replacing playback or writing to the playlist.

use std::collections::VecDeque;

use rand::seq::IteratorRandom as _;

use super::*;

const SONGS_BETWEEN_SUGGESTIONS: u8 = 3;
const RECENT_SONGS: usize = 64;

#[derive(Default)]
pub(super) struct SmartShuffle {
    target: Option<Target>,
    songs: u8,
    requested: Option<String>,
    search: Option<u64>,
    searched: Option<String>,
    queued: Option<String>,
    recent: VecDeque<String>,
}

impl App {
    pub fn smart_shuffle_active(&self) -> bool {
        self.smart_shuffle.target.as_ref() == Some(&self.target()) && self.smart_shuffle_available()
    }

    pub(crate) fn smart_shuffle_available(&self) -> bool {
        matches!(self.target(), Target::Local | Target::Remote(Some(_)))
    }

    pub(super) fn cycle_shuffle(&mut self) {
        let shuffle = self.shuffle_wanted || self.now_playing().is_some_and(|now| now.shuffle);
        if self.smart_shuffle_active() {
            self.set_shuffle(false);
        } else if shuffle && self.smart_shuffle_available() {
            self.toggle_smart_shuffle();
        } else {
            self.set_shuffle(!shuffle);
        }
    }

    pub(super) fn toggle_smart_shuffle(&mut self) {
        if self.smart_shuffle_active() {
            self.disable_smart_shuffle();
        } else if self.smart_shuffle_available() {
            let target = self.target();
            let shuffled = match &target {
                Target::Local => self.local.shuffle,
                Target::Remote(device) => self.remote_fresh().is_some_and(|remote| {
                    remote.state.shuffle_state
                        && remote
                            .state
                            .device
                            .as_ref()
                            .and_then(|device| device.id.as_ref())
                            == device.as_ref()
                }),
            };
            if !self.shuffle_wanted || !shuffled {
                self.set_shuffle(true);
            }
            self.smart_shuffle.target = Some(target);
            self.clear_smart_shuffle_context();
            if self.library.liked.items.is_empty() {
                self.ensure_liked_songs();
            }
            if let Some(now) = self.now_playing_live() {
                self.smart_shuffle_track_started(&now, false);
            }
        }
    }

    pub(super) fn disable_smart_shuffle(&mut self) {
        self.clear_smart_shuffle_context();
        self.smart_shuffle = SmartShuffle::default();
    }

    pub(super) fn clear_smart_shuffle_context(&mut self) {
        // Offer the first discovery with the first song of each context.
        self.smart_shuffle.songs = SONGS_BETWEEN_SUGGESTIONS - 1;
        self.smart_shuffle.requested = None;
        self.smart_shuffle.search = None;
        self.smart_shuffle.searched = None;
        self.cancel_smart_shuffle_queue_item();
    }

    pub(super) fn cancel_smart_shuffle_queue_item(&mut self) {
        let Some(uri) = self.smart_shuffle.queued.take() else {
            return;
        };
        self.backend
            .player(PlayerCommand::RemoveSmartShuffleSuggestion(uri));
        self.queue_recheck_at = Some(Instant::now() + QUEUE_RECHECK);
    }

    pub(super) fn smart_shuffle_track_started(&mut self, now: &NowPlaying, queued_by_hand: bool) {
        if self.smart_shuffle.target.is_none() {
            return;
        }
        if !self.smart_shuffle_active() {
            self.disable_smart_shuffle();
            return;
        }
        if now.is_episode {
            return;
        }
        self.smart_shuffle.recent.push_back(now.uri.clone());
        if self.smart_shuffle.recent.len() > RECENT_SONGS {
            self.smart_shuffle.recent.pop_front();
        }
        if self.smart_shuffle.queued.as_deref() == Some(&now.uri) {
            self.smart_shuffle.queued = None;
            self.smart_shuffle.songs = 0;
            return;
        }
        if queued_by_hand || now.repeat == RepeatMode::Track {
            return;
        }
        self.smart_shuffle.songs = (self.smart_shuffle.songs + 1).min(SONGS_BETWEEN_SUGGESTIONS);
        if !self.smart_shuffle_can_suggest(now) || self.smart_shuffle.requested.is_some() {
            return;
        }
        if self.settings.smart_shuffle_v2
            && !self.settings.new_backend
            && self.smart_shuffle.search.is_none()
            && self.smart_shuffle.searched.as_deref() != Some(now.uri.as_str())
            && now.uri.starts_with("spotify:track:")
        {
            self.load_generation = self.load_generation.wrapping_add(1);
            let serial = self.load_generation;
            self.smart_shuffle.search = Some(serial);
            self.smart_shuffle.searched = Some(now.uri.clone());
            self.backend.api(ApiRequest::SmartShuffleDiscovery {
                serial,
                seed: now.uri.clone(),
            });
            return;
        }
        let favorite = self.smart_shuffle_favorite(now);
        if !now.local && !(self.settings.new_backend && self.local.connected) {
            if let Some(artist) = favorite
                .and_then(|track| track.artists.first())
                .map(|artist| artist.name.clone())
                && self.request_smart_shuffle_artist(now, &artist)
            {
                return;
            }
            self.smart_shuffle_top_tracks_ready();
            return;
        }
        let seed = favorite.map_or(now.uri.as_str(), |track| track.uri.as_str());
        if !self.local.connected || util::station_uri(seed).is_none() {
            self.smart_shuffle_top_tracks_ready();
            return;
        }
        let seed = seed.to_owned();
        self.smart_shuffle.requested = Some(seed.clone());
        self.load_radio(&seed);
        // An earlier visit or a previous cycle may already have the radio.
        if self
            .radio_pages
            .get(&seed)
            .is_some_and(|page| page.songs.get().is_some())
        {
            self.smart_shuffle_radio_ready(&seed);
        }
    }

    fn smart_shuffle_favorite(&self, now: &NowPlaying) -> Option<&Track> {
        let favorites = self
            .library
            .liked
            .items
            .iter()
            .map(|saved| &saved.track)
            .filter(|track| {
                track.uri != now.uri
                    && track.uri.starts_with("spotify:track:")
                    && !self.settings.smart_shuffle_excluded.contains(&track.uri)
                    && !track.is_local
                    && track.is_playable != Some(false)
            });
        // Prefer a favorite with an artist from the current song so discoveries
        // fit both the current playlist and the listener's taste.
        favorites
            .clone()
            .filter(|track| {
                track.artists.iter().any(|artist| {
                    now.artists
                        .iter()
                        .any(|current| match (&artist.id, &current.id) {
                            (Some(left), Some(right)) => left == right,
                            _ => !artist.name.is_empty() && artist.name == current.name,
                        })
                })
            })
            .choose(&mut rand::rng())
            .or_else(|| favorites.choose(&mut rand::rng()))
    }

    pub(super) fn smart_shuffle_radio_ready(&mut self, seed: &str) {
        if self.smart_shuffle.requested.as_deref() != Some(seed) {
            return;
        }
        self.smart_shuffle.requested = None;
        let Some(now) = self.now_playing_live() else {
            return;
        };
        if (!now.local && !self.settings.new_backend) || !self.smart_shuffle_can_suggest(&now) {
            return;
        }
        let suggestion = self
            .radio_pages
            .get(seed)
            .and_then(|page| page.songs.get())
            .and_then(|tracks| self.smart_shuffle_suggestion(tracks, &now.uri, seed))
            .cloned();
        if let Some(track) = suggestion {
            self.enqueue_smart_shuffle(track, now.local);
        } else {
            self.smart_shuffle_top_tracks_ready();
        }
    }

    fn smart_shuffle_can_suggest(&self, now: &NowPlaying) -> bool {
        self.smart_shuffle_active()
            && !now.is_episode
            && now.repeat != RepeatMode::Track
            && self.manual_queue.is_empty()
            && self.smart_shuffle.queued.is_none()
            && self.network_reachable
            && self.smart_shuffle.songs >= SONGS_BETWEEN_SUGGESTIONS
    }

    pub(super) fn smart_shuffle_top_tracks_ready(&mut self) {
        let Some(now) = self.now_playing_live() else {
            return;
        };
        if !self.smart_shuffle_can_suggest(&now)
            || self.smart_shuffle.requested.is_some()
            || self.smart_shuffle.search.is_some()
        {
            return;
        }
        let candidate = [self.home.top_tracks.get(), self.playlist_suggestions.get()]
            .into_iter()
            .flatten()
            .find_map(|tracks| self.smart_shuffle_suggestion(tracks, &now.uri, &now.uri))
            .cloned();
        if let Some(track) = candidate {
            self.enqueue_smart_shuffle(track, now.local);
            return;
        }
        if matches!(self.playlist_suggestions, Loadable::NotLoaded) {
            self.playlist_suggestions = Loadable::Loading;
            self.backend.api(ApiRequest::PlaylistSuggestions);
        } else if let Some(artist) = now.artists.first() {
            self.request_smart_shuffle_artist(&now, &artist.name);
        }
    }

    fn request_smart_shuffle_artist(&mut self, now: &NowPlaying, artist: &str) -> bool {
        let artist = artist.replace('"', "");
        if artist.trim().is_empty()
            || self.smart_shuffle.search.is_some()
            || self.smart_shuffle.searched.as_deref() == Some(now.uri.as_str())
        {
            return false;
        }
        self.load_generation = self.load_generation.wrapping_add(1);
        let serial = self.load_generation;
        self.smart_shuffle.search = Some(serial);
        self.smart_shuffle.searched = Some(now.uri.clone());
        self.backend
            .api(ApiRequest::SmartShuffleTracks { serial, artist });
        true
    }

    pub(super) fn smart_shuffle_discovery_ready(&mut self, serial: u64, tracks: Vec<Track>) {
        if self.smart_shuffle.search != Some(serial) {
            return;
        }
        if !self.settings.smart_shuffle_v2 || self.settings.new_backend {
            self.smart_shuffle.search = None;
            self.smart_shuffle_top_tracks_ready();
            return;
        }
        self.smart_shuffle_search_ready(serial, tracks);
    }

    pub(super) fn smart_shuffle_search_ready(&mut self, serial: u64, tracks: Vec<Track>) {
        if self.smart_shuffle.search != Some(serial) {
            return;
        }
        self.smart_shuffle.search = None;
        let Some(now) = self.now_playing_live() else {
            return;
        };
        if !self.smart_shuffle_can_suggest(&now) || self.smart_shuffle.requested.is_some() {
            return;
        }
        if self.smart_shuffle.searched.as_deref() == Some(now.uri.as_str())
            && let Some(track) = self
                .smart_shuffle_suggestion(&tracks, &now.uri, &now.uri)
                .cloned()
        {
            self.enqueue_smart_shuffle(track, now.local);
        } else {
            self.smart_shuffle_top_tracks_ready();
        }
    }

    fn enqueue_smart_shuffle(&mut self, track: Track, local: bool) {
        if local && self.local.connected {
            let uri = track.uri;
            self.smart_shuffle.queued = Some(uri.clone());
            self.backend.player(PlayerCommand::AddToQueue(uri));
            self.queue_recheck_at = Some(Instant::now() + QUEUE_RECHECK);
        } else if !local {
            self.smart_shuffle.songs = 0;
            self.smart_shuffle.recent.push_back(track.uri.clone());
            if self.smart_shuffle.recent.len() > RECENT_SONGS {
                self.smart_shuffle.recent.pop_front();
            }
            self.queue_one(track.uri, track.name, false);
        }
    }

    fn smart_shuffle_suggestion<'a>(
        &self,
        tracks: &'a [Track],
        current: &str,
        seed: &str,
    ) -> Option<&'a Track> {
        let mut excluded: HashSet<&str> = self
            .smart_shuffle
            .recent
            .iter()
            .map(String::as_str)
            .collect();
        excluded.insert(seed);
        excluded.insert(current);
        excluded.extend(
            self.settings
                .smart_shuffle_excluded
                .iter()
                .map(String::as_str),
        );
        excluded.extend(
            self.library
                .liked
                .items
                .iter()
                .map(|saved| saved.track.uri.as_str()),
        );
        if let Some(queue) = self.queue.get() {
            excluded.extend(queue.queue.iter().map(PlayableItem::uri));
        }
        if let Some(list) = &self.local_list {
            excluded.extend(list.iter().map(String::as_str));
        }
        let context = self.playing_context_uri();
        if let Some(id) = context
            .as_deref()
            .and_then(|uri| uri.strip_prefix("spotify:playlist:"))
            && let Some(page) = self.playlist_pages.get(id)
        {
            excluded.extend(
                page.items
                    .items
                    .iter()
                    .filter_map(|row| row.playable())
                    .map(PlayableItem::uri),
            );
        }
        radio_suggestion(
            tracks
                .iter()
                .filter(|track| self.is_saved(&track.uri) != Some(true)),
            &excluded,
        )
    }
}

fn radio_suggestion<'a>(
    mut tracks: impl Iterator<Item = &'a Track>,
    excluded: &HashSet<&str>,
) -> Option<&'a Track> {
    tracks.find(|track| {
        track.uri.starts_with("spotify:track:")
            && !track.is_local
            && track.is_playable != Some(false)
            && !excluded.contains(track.uri.as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_skips_tracks_in_the_context_or_recent_playback() {
        let track = |id: &str, playable| Track {
            uri: format!("spotify:track:{id}"),
            is_playable: playable,
            ..Track::default()
        };
        let tracks = [
            track("recent", None),
            track("in-playlist", Some(true)),
            track("unavailable", Some(false)),
            track("suggested", Some(true)),
        ];
        let excluded = HashSet::from(["spotify:track:recent", "spotify:track:in-playlist"]);
        assert_eq!(
            radio_suggestion(tracks.iter(), &excluded).map(|track| track.uri.as_str()),
            Some("spotify:track:suggested"),
        );
    }
}
