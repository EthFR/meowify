//! Spotifast's internals, exposed so diagnostics and tests can reach them.

pub mod account_cache;
mod ai_playlist;
pub mod api;
pub mod app;
#[cfg(target_os = "linux")]
pub mod appearance;
pub mod auth;
pub mod autoscroll;
pub mod backend;
pub mod bidi;
pub mod cast;
pub mod credentials;
#[cfg(any(test, feature = "demo"))]
pub mod demo;
pub mod device_history;
mod discord;
pub mod discovery;
pub mod emoji;
pub mod eq;
pub mod extensions;
pub mod history;
pub mod http;
#[cfg(target_os = "linux")]
pub mod hyprland;
pub mod i18n;
pub mod images;
pub mod liked;
pub mod limiter;
pub mod link;
pub mod live_events;
pub mod local_tags;
pub mod lyrics;
#[cfg(target_os = "macos")]
pub mod mac_links;
#[cfg(target_os = "macos")]
pub mod mac_menu;
#[cfg(target_os = "macos")]
pub mod mac_notch;
#[cfg(target_os = "macos")]
pub mod mac_touchbar_crash_guard;
pub mod made_for_you;
pub mod milkdrop;
pub mod mix;
pub mod model;
pub mod motion;
pub mod music_videos;
pub mod new_releases;
pub mod notch;
pub mod notes;
pub mod opener;
pub mod paths;
pub mod player;
pub mod playlist_cover;
mod playlist_transfer;
pub mod power;
pub mod prerelease;
mod private_music;
pub mod resample;
pub mod session_reads;
pub mod settings;
pub mod single_instance;
pub mod sink;
pub mod skin;
pub mod skin_previews;
pub mod soloist;
pub mod song_dna;
pub mod sonos;
mod storage;
pub mod system_fonts;
pub mod terminate;
pub mod theme;
pub mod thumbbar;
pub mod ui;
pub mod updates;
pub mod util;
pub mod vis;
pub mod winamp;
pub mod window;
#[cfg(windows)]
pub mod windows_tray;
pub mod zeroconf;
