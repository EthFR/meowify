//! Portable playlist export and Spotify-side copying.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::api::models::{Playlist, TrackCount};
use crate::api::{ApiClient, ApiError};

#[derive(Clone, Debug)]
pub struct CopyResult {
    pub playlist: Playlist,
    pub copied: usize,
    pub skipped: usize,
    pub error: Option<ApiError>,
}

pub(crate) fn spotify_link(uri: &str) -> Option<String> {
    let (kind, id) = uri.strip_prefix("spotify:")?.split_once(':')?;
    if !matches!(kind, "track" | "episode")
        || id.is_empty()
        || !id.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(format!("https://open.spotify.com/{kind}/{id}"))
}

pub(crate) async fn duplicate(
    api: &ApiClient,
    name: &str,
    uris: &[String],
    skipped: usize,
) -> Result<CopyResult, ApiError> {
    let original: String = name.chars().take(93).collect();
    create_with_items(api, &format!("{original} (copy)"), uris, skipped).await
}

pub(crate) async fn create_with_items(
    api: &ApiClient,
    name: &str,
    uris: &[String],
    skipped: usize,
) -> Result<CopyResult, ApiError> {
    let mut playlist = api.create_playlist(name, false, "").await?;
    let mut copied = 0;
    let mut error = None;
    for chunk in uris.chunks(100) {
        match api.add_playlist_items(&playlist.id, chunk, None).await {
            Ok(snapshot) => {
                playlist.snapshot_id = snapshot.or(playlist.snapshot_id);
                copied += chunk.len();
            }
            Err(failure) => {
                error = Some(failure);
                break;
            }
        }
    }
    playlist.items_count = Some(TrackCount {
        total: copied as u32,
    });
    Ok(CopyResult {
        playlist,
        copied,
        skipped,
        error,
    })
}

pub(crate) fn blend_tracks(
    first: &[crate::api::models::PlaylistItem],
    second: &[crate::api::models::PlaylistItem],
) -> Vec<String> {
    let mut uris = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for index in 0..first.len().max(second.len()) {
        for row in [first.get(index), second.get(index)].into_iter().flatten() {
            if let Some(item) = row.playable()
                && spotify_link(item.uri()).is_some()
                && seen.insert(item.uri())
            {
                uris.push(item.uri().to_owned());
            }
        }
    }
    uris
}

pub struct ExportEntry {
    pub title: String,
    pub duration_ms: u32,
    pub location: Option<Location>,
}

pub enum Location {
    Spotify(String),
    Local(PathBuf),
}

pub struct Exported {
    pub directory: PathBuf,
    pub local_files: usize,
    pub missing: usize,
}

fn clean_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .take(70)
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(['.', ' ']);
    if cleaned.is_empty() {
        "Playlist".into()
    } else {
        cleaned.into()
    }
}

pub(crate) fn export(parent: &Path, name: &str, entries: &[ExportEntry]) -> io::Result<Exported> {
    let base = format!("Playlist - {}", clean_name(name));
    let directory = (1..=100)
        .find_map(|suffix| {
            let path = parent.join(if suffix == 1 {
                base.clone()
            } else {
                format!("{base} ({suffix})")
            });
            match fs::create_dir(&path) {
                Ok(()) => Some(Ok(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
                Err(error) => Some(Err(error)),
            }
        })
        .unwrap_or_else(|| {
            Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Folder name is already in use.",
            ))
        })?;
    let mut playlist = String::from("#EXTM3U\n");
    let mut local = HashMap::new();
    let mut missing = 0;
    for (index, entry) in entries.iter().enumerate() {
        let title = entry.title.replace(['\r', '\n'], " ");
        let location = match &entry.location {
            Some(Location::Spotify(url)) => Some(url.as_str()),
            Some(Location::Local(source)) => {
                if !local.contains_key(source) {
                    let label = source.file_stem().unwrap_or_default().to_string_lossy();
                    let extension = source
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .unwrap_or("audio");
                    let file = format!(
                        "{:04} - {}.{}",
                        index + 1,
                        clean_name(&label),
                        clean_name(extension)
                    );
                    // The destination folder is newly created by this export.
                    let copied = fs::copy(source, directory.join(&file)).is_ok();
                    if copied {
                        local.insert(source.clone(), file);
                    } else {
                        let _ = fs::remove_file(directory.join(&file));
                    }
                }
                local.get(source).map(String::as_str)
            }
            None => None,
        };
        if let Some(location) = location {
            let _ = writeln!(
                playlist,
                "#EXTINF:{},{title}\n{location}",
                entry.duration_ms / 1000
            );
        } else {
            missing += 1;
            let _ = writeln!(playlist, "# Unavailable: {title}");
        }
    }
    fs::write(directory.join("playlist.m3u8"), playlist)?;
    Ok(Exported {
        directory,
        local_files: local.len(),
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_alternates_sources_and_only_keeps_one_copy_per_track() {
        use crate::api::models::{PlayableItem, PlaylistItem, Track};
        let row = |id: &str| PlaylistItem {
            item: Some(PlayableItem::Track(Track {
                uri: format!("spotify:track:{id}"),
                ..Default::default()
            })),
            ..Default::default()
        };
        let first = [row("a"), row("c"), row("b"), row("e")];
        let second = [row("b"), row("d")];
        assert_eq!(
            blend_tracks(&first, &second),
            ["a", "b", "c", "d", "e"].map(|id| format!("spotify:track:{id}"))
        );
    }

    #[test]
    fn export_keeps_order_reuses_local_copies_and_keeps_existing_folders() {
        let parent = std::env::temp_dir().join(format!("spotifast-export-{}", std::process::id()));
        fs::create_dir_all(&parent).unwrap();
        let source = parent.join("Example Song.flac");
        fs::write(&source, b"local audio bytes").unwrap();
        let entry = |title: &str, location| ExportEntry {
            title: title.into(),
            duration_ms: 2000,
            location,
        };
        let entries = [
            entry(
                "Streaming track",
                spotify_link("spotify:track:abc123").map(Location::Spotify),
            ),
            entry("Local\nSong", Some(Location::Local(source.clone()))),
            entry("Repeated", Some(Location::Local(source))),
            entry("Missing", None),
        ];
        let first = export(&parent, "Live / Mix", &entries).unwrap();
        let second = export(&parent, "Live / Mix", &entries).unwrap();
        assert_ne!(first.directory, second.directory);
        assert_eq!(first.local_files, 1);
        assert_eq!(first.missing, 1);
        let playlist = fs::read_to_string(first.directory.join("playlist.m3u8")).unwrap();
        assert_eq!(
            playlist,
            "#EXTM3U\n#EXTINF:2,Streaming track\nhttps://open.spotify.com/track/abc123\n#EXTINF:2,Local Song\n0002 - Example Song.flac\n#EXTINF:2,Repeated\n0002 - Example Song.flac\n# Unavailable: Missing\n"
        );
        assert_eq!(
            fs::read(first.directory.join("0002 - Example Song.flac")).unwrap(),
            b"local audio bytes"
        );
        assert!(spotify_link("spotify:track:abc\n#EXTM3U").is_none());
        fs::remove_dir_all(parent).unwrap();
    }
}
