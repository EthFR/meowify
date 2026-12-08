# Meowify: playback details, video discovery and song DNA

Status: design and integration contract, 2026-12-08. This document does not
assert that every listed integration is implemented or that provider access is
approved. See the implementation and tests for the current delivered subset.

## Goals

- Keep the native Rust/egui app fast and recognizably Meowify, not a recreation
  of Spotify's interface. Retain the existing album-tinted palette, spacing,
  accessibility and player controls.
- Give listeners explicit control over the Now Playing details card.
- Provide a clearly labelled video discovery experience and an independent
  music facts panel ("Song DNA") with honest source attribution and failure
  states.
- Describe future discovery features and optional provider credentials without
  requiring keys to build or start the application.
- Never add another source for Spotify audio, download protected audio, use
  undocumented endpoints for new features, or claim that provider data is
  Spotify's own ranking or recommendations.

## Provider and policy boundaries

Spotify's [Developer Policy](https://developer.spotify.com/policy) and
[compliance guidance](https://developer.spotify.com/compliance-tips) prohibit
cross-service content/stream integration, audio/video synchronization,
derived Spotify content/listener analytics, use of Spotify content in AI
models, and replication of its core experience without permission. Spotify's
[February 2026 migration](https://developer.spotify.com/documentation/web-api/tutorials/february-2026-migration-guide)
also removes multiple discovery and metadata APIs for Development Mode apps.

Therefore this design separates independent, manually requested music research
from the Spotify playback pipeline. Opening an external website is navigation
rather than a substitute player. It must not automatically transfer Spotify
track/artist identifiers, query terms derived from the Spotify connection,
credentials, history, playback state or timing to another provider. An
independent discovery workflow should accept search text provided directly by
the listener and must not profile Spotify listening activity. No in-app
YouTube playback, automatic switching of audio streams, Canvas replication,
video synchronization, or background audio extraction is proposed. More
tightly integrated behavior requires written provider permission and any
required licenses before enabling it. Existing Spotify playback behavior is
not changed by this document.

## User experience

### Playing card

Use the existing Now Playing dock (`src/ui/now_playing.rs`) and player bar
(`src/ui/player_bar.rs`). Use existing icon/button primitives, a tool tip that
names the action (Show / Hide Now Playing), and an active state when visible.
Keep an accessible route to reopen the panel when it is hidden. Narrow windows
may place secondary actions in the card or existing overflow menu rather than
shrinking the transport buttons. No player state changes when showing or
hiding the details panel.

### Videos

Make the video action explicit and distinct from transport. Use a small video
icon, labelled "Find music video" or "Open video search". Open independent
video discovery with manually supplied title/artist. Clearly distinguish
external navigation from playing a Spotify recording. Return to the regular
music card without changing Spotify playback, volume, queue, seek or repeat.
Do not show "Switch to video" as a working synchronized mode when none exists.
The native private-music workflow can continue to open user-owned, supported
local video files independently of Spotify as it already does.

If an independent video search provider is configured and enabled, show
matching candidates with title, channel, duration if supplied, and a link to
the provider's site. Let the listener choose the result: a cover, lyric video,
concert recording or alternate cut must not silently be called the official
video. A missing key, no matches or restricted/unavailable video keeps the
ordinary card usable. Do not embed a browser engine or accept arbitrary
unvalidated media URLs.

### Song DNA

A compact expansion panel for independently sourced recording facts. The
listener selects a provider result using a manually entered recording query.
Show provider name and recording identity, then only available facts:

- Release, artists, contributors, ISRC and tags when supplied.
- BPM, key, mode, energy, danceability, acousticness, instrumentalness,
  speechiness, liveness, valence or loudness only where an authorized
  independent audio-features provider supplies them.
- Numeric facts are accompanied by their units. Scores are labelled
  provider estimates; they are not measured from Meowify playback.
- Unknown fields are omitted or labelled unavailable, never zero-filled.
  Do not infer genres, track equivalence, mood or an official ranking from
  absent data. Show conflicting provider values as different sources.

Use ordinary short rows or horizontal score bars and existing text contrast
standards. Avoid new global settings or a new theme. The panel should render
well in light/dark themes and small/large windows.

## Provider candidates and credentials

These are implementation candidates for a separately sourced discovery surface
or independent local-media workflow, not a promise of Spotify integration.
Treat provider terms, quotas and access as release gates. Never check keys into
git, bundle them in a release binary, or include them in log or error text.

| Provider | Independent use | Configuration |
|---|---|---|
| [YouTube Data API](https://developers.google.com/youtube/data/reference/rest/v3/search/list) | Music video discovery | `MEOWIFY_YOUTUBE_API_KEY` |
| [Last.fm API](https://www.last.fm/api) | Similar recordings/artists, tags, top tracks, charts | `LASTFM_API_KEY` |
| [MusicBrainz](https://musicbrainz.org/doc/MusicBrainz_API) | Recording, credits, release metadata, MBIDs | No key for public reads; identifiable user-agent |
| [ListenBrainz](https://listenbrainz.readthedocs.io/en/latest/) | Collaborative recommendations for a separately connected, consenting ListenBrainz user | Optional `LISTENBRAINZ_TOKEN`; public username where eligible |
| [ReccoBeats](https://reccobeats.com/) | Independent recommendations and audio features if its provider terms and identity mapping permit use | No key for documented recording audio-features endpoint; manual provider UUID |
| [Ticketmaster](https://developer.ticketmaster.com/products-and-docs/apis/discovery-api/v2/) | Independent event search | `TICKETMASTER_API_KEY` (existing) |
| [SeatGeek](https://seatgeek.com/platform) | Independent event search | `SEATGEEK_CLIENT_ID` (existing) |

Provide developer credentials through the environment or existing secure local
credential infrastructure rather than adding permanent plaintext settings. A
distributed desktop client cannot conceal a shared developer secret, so
users/developers must supply their own credentials when a provider permits
that model. Do not upload them anywhere other than the relevant provider.
Keep optional providers disabled when not configured.

### Example documented requests

The following endpoints require URL-encoded arguments, timeouts, quota
handling and validation. Never pass the Spotify bearer into any of these.

- YouTube: `GET https://www.googleapis.com/youtube/v3/search` with
  `part=snippet&type=video&videoCategoryId=10&maxResults=10&q=<manual-query>&key=<key>`;
  validate video IDs and use a provider-hosted watch page for viewing.
  Check quota in the Google project's dashboard; searches are separately
  quota-limited. See [YouTube API terms](https://developers.google.com/youtube/terms/api-services-terms-of-service).
- Last.fm: `GET https://ws.audioscrobbler.com/2.0/` with `api_key`,
  `format=json`, `method=artist.gettoptracks` plus `artist`;
  `track.getsimilar` plus `artist` and `track`; `artist.getsimilar` plus
  `artist`; `tag.gettoptracks` plus `tag`. Review licensing and commercial
  use in its [API terms](https://www.last.fm/api/tos).
- MusicBrainz: `GET https://musicbrainz.org/ws/2/recording?query=<query>&fmt=json`
  then a recording lookup by its MBID if additional fields are needed.
  Follow [rate limiting](https://musicbrainz.org/doc/MusicBrainz_API/Rate_Limiting)
  and [search syntax](https://musicbrainz.org/doc/MusicBrainz_API/Search).
- ListenBrainz: `GET https://api.listenbrainz.org/1/cf/recommendation/user/<username>/recording`.
  Returns ranked recording MBIDs or a no-content response for a user who
  lacks recommendations. The [recommendation endpoint](https://listenbrainz.readthedocs.io/en/latest/users/api/recommendation.html)
  is experimental.
- ReccoBeats: `GET https://api.reccobeats.com/v1/track/{id}/audio-features`
  with an independently supplied ReccoBeats UUID. See the
  [official audio features reference](https://reccobeats.com/docs/apis/get-track-audio-features).
  Its availability has not been live-tested here. Do not transfer Spotify IDs.
  Recommendation resources remain future work.

## Independent generated discovery roadmap

These are original feature ideas using a person's independently supplied
preferences and permitted provider data, not Spotify-generated playlists or
new features that mine Spotify listening history.

| Feature | Candidate sources and behavior |
|---|---|
| Artist picks and similar artists | Last.fm artist rankings/similarity, source clearly attributed |
| Recording suggestions | Last.fm track similarity or independent ReccoBeats seeds |
| Daily rotation | Rotate manually chosen seeds, diversify artists, deduplicate recordings |
| Weekly exploration | Independently generate a fresh ranked discovery list once per user-selected week |
| Recent releases | MusicBrainz releases from manually selected artists |
| Genre trail | Last.fm tags and similar recordings |
| Prompted discovery | Parse user-supplied genres, moods and artist names into independent provider queries; no Spotify data/AI ingestion |
| Listening insights | Consenting ListenBrainz users only, respecting that service's public-data behavior |
| Events | Existing Ticketmaster and SeatGeek independent search |

Do not claim exact Spotify Smart Shuffle, DJ, radio, daily mixes, video
podcasts, Canvas, Wrapped or Jam. Do not insert independent recommendations
into active Spotify playback or automatically transfer external metadata into
Spotify; review and obtain permission before creating any cross-service
playlist or queue integration. Existing native controls retain their current
behavior.

## Native architecture

- Follow `AGENTS.md` and `CONTRIBUTING.md`: views emit `Action` variants
  defined in `src/model.rs`; `src/app.rs` applies actions after drawing.
- Optional provider calls, if approved, use `src/backend.rs` runtime and
  `src/http.rs` shared proxy-aware HTTP transport. Keep provider-specific
  code isolated, typed and asynchronous. Never block the UI on network/disk.
- Use request generations and recording identity to suppress stale replies;
  cancel or discard results after panel closure or a new search. Limit
  concurrency, obey retry guidance and `429` responses, cap result sizes and
  use bounded caching where provider terms permit.
- Keep Spotify, local files and independent catalog identities distinct.
  Prefer MBID/ISRC when explicitly supplied by an independent source; do not
  silently accept a title-only ambiguous match.
- UI states: not requested, loading, loaded, no result, unavailable
  credentials, rate limited, failed, provider disabled. No mock results in
  the live app. Demo data must be explicitly marked as such.
- Use safe external-browser navigation only after a deliberate click.
  Validate destination scheme and host; no command construction from input.
  Do not change player state or extract any audio/video.
- Preserve existing settings compatibility and the queue contract. Read
  `docs/_reference/how-it-connects.md` and `docs/_reference/queue.md`
  before changing the corresponding subsystem.

## Acceptance checks

1. The playing card icon toggles visibility and remains available to reopen.
2. Opening/closing video discovery or DNA never changes playback or queue.
3. Independent search is explicit, manually entered, and does not disclose
   Spotify tokens, IDs, listening history or metadata to external providers.
4. Unsupported playback methods are not presented as functional.
5. Missing optional credentials and offline/rate-limited responses are usable
   and recoverable without a crash or fake data.
6. Partial metadata and unknown audio features render honestly.
7. Stale replies cannot overwrite the active search or selection.
8. Native layout stays readable in narrow/normal widths and both themes.
9. Focused regression tests, `cargo fmt`, applicable Clippy/tests and
   demo-mode review are complete or their environmental blocker is reported.
10. Documentation accurately distinguishes shipped UI from roadmap and
    any written-approval or licensing gates.


## Initial implementation

The Now Playing card now has a dedicated monitor toggle. The existing media
selector opens Video & Song DNA, with a keyless external YouTube search, an
optional YouTube Data API candidate list, and ReccoBeats recording estimates.
The search inputs are independent and are not populated from Spotify. No
synchronized or embedded video mode is implemented. Automatic matching and the other roadmap items remain design-only; see the later New Backend section for generated mixes.

### Developer key setup

Set the variable in the shell that launches the client (do not commit the
actual value). On PowerShell: `$env:MEOWIFY_YOUTUBE_API_KEY = "your-key"`.
On Bash: `export MEOWIFY_YOUTUBE_API_KEY="your-key"`. Then launch Meowify
from that shell. The keyless browser link and Song DNA lookup work without
this key, subject to provider availability. A key for a roadmap provider
does not enable its feature until the corresponding integration is built.

## Party / Jam

A separate resizable right panel, with Party, Members and Settings tabs,
shares the existing queue width and replaces the other playback side panels.
It opens validated native invitation links and exposes the normal Spotify
Connect device picker and playback queue without changing their semantics.
Host and member controls hand off to Spotify; they never display fabricated
participants or permission values.

Meowify's pinned librespot revision (46053103d75932e3fa66250d794d4dd827e67c93)
contains the social_connect_v2 SessionUpdate schema. The Spirc handler updates
the playback session ID for its own host device but explicitly leaves Jam
support for future work. No supported public API for native management was
verified. Do not expose member/permission changes as working until there is
an authorized provider with tested operations. No new private endpoints,
credentials, or backend service are used by the panel.


## New Backend experiment

Settings → Experiments → New Backend is an opt-in, persisted switch, off by
default. It enables the new artist discography and radio-derived Home
recommendations routes, and remote-device Smart Shuffle radio suggestions when
a playback session is connected. The existing same-account check and Web API
fallbacks remain in force. Existing playback, Spotify-generated mixes, AI
prompted playlists, external video discovery and Song DNA retain their
independent provider routes; this switch does not enable unimplemented providers
or native Jam management. No credentials or external endpoints are added.

### Generated mixes and independent providers

New Backend now saves account-scoped Meowify Daily (up to 10 tracks) and
Meowify Weekly (up to 20 tracks) on successful Spotify recommendations.
UTC day and Monday-based week identifiers prevent a refresh from changing a
mix mid-period. On the next successful Home refresh after rollover, the
mix is replaced. Old mixes survive a failed request, and saving as a private
Spotify playlist is an explicit action. No automatic writes or cross-service
identity matching are performed.

The same Home surface offers independent, manually initiated artist/genre
picks from Last.fm, MusicBrainz recording search, ListenBrainz collaborative
recommendations, Deezer search, and ReccoBeats UUID recommendations. Only
Last.fm requires a key for these reads (LASTFM_API_KEY). MusicBrainz lookups
are serialized and paced; results retain the provider's identity. Deezer
access and ReccoBeats recommendations remain experimental until live verified.
External results open provider links and do not enter the Spotify queue.
New Backend prefers radio for Smart Shuffle, while the older separate Smart
Shuffle 2.0 experiment retains its explicit opt-in outside New Backend.
