//! Files and playback that stay on this computer, independent of Spotify.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use librespot_playback::audio_backend::Sink as _;
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use librespot_playback::mixer::VolumeGetter;

use crate::sink::{AudioControl, RodioSink};

pub(crate) fn folder(dirs: &crate::paths::AppDirs) -> PathBuf {
    dirs.state.join("private-music")
}

pub(crate) fn is_video(path: &Path) -> bool {
    extension_is(path, &["mp4", "webm"])
}

fn extension_is(path: &Path, allowed: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            allowed
                .iter()
                .any(|kind| extension.eq_ignore_ascii_case(kind))
        })
}

fn supported(path: &Path) -> bool {
    is_video(path) || extension_is(path, &["mp3", "flac"])
}

pub(crate) fn list(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = folder.read_dir() else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| supported(path))
        .collect();
    paths.sort();
    paths
}

pub(crate) fn import(folder: &Path, sources: &[PathBuf]) -> usize {
    let mut failed = 0;
    for source in sources {
        if import_file(folder, source).is_err() {
            failed += 1;
        }
    }
    failed
}

fn import_file(folder: &Path, source: &Path) -> io::Result<()> {
    if !supported(source) || !source.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected an MP3, FLAC, MP4 or WebM file",
        ));
    }
    validate_media(source, source)?;
    fs::create_dir_all(folder)?;
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let extension = source.extension().unwrap_or_default().to_string_lossy();
    let target = next_path(folder, &stem, &extension);
    let partial = target.with_extension("part");
    let result = fs::copy(source, &partial).and_then(|_| fs::rename(&partial, target));
    if result.is_err() {
        let _ = fs::remove_file(partial);
    }
    result
}

fn next_path(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    (0..)
        .map(|index| {
            if index == 0 {
                folder.join(format!("{stem}.{extension}"))
            } else {
                folder.join(format!("{stem} ({index}).{extension}"))
            }
        })
        .find(|path| !path.exists())
        .unwrap()
}

fn validate_media(path: &Path, name: &Path) -> io::Result<()> {
    if is_video(name) {
        let mut header = [0; 12];
        File::open(path)?.read_exact(&mut header)?;
        if (extension_is(name, &["mp4"]) && &header[4..8] == b"ftyp")
            || (extension_is(name, &["webm"]) && header.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]))
        {
            return Ok(());
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected video format",
        ));
    }
    open(path).map(|_| ()).map_err(io::Error::other)
}

pub(crate) fn direct_media_url(input: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(input.trim()).ok()?;
    let host = url.host_str()?;
    let platform = ["spotify.com", "youtube.com", "youtu.be", "googlevideo.com"]
        .iter()
        .any(|domain| {
            host == *domain
                || host
                    .strip_suffix(domain)
                    .is_some_and(|part| part.ends_with('.'))
        });
    let filename = url.path_segments()?.next_back()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && !platform
        && supported(Path::new(filename)))
    .then_some(url)
}

pub(crate) async fn download(folder: &Path, input: &str) -> Result<Vec<PathBuf>, String> {
    use tokio::io::AsyncWriteExt;
    const MAX_BYTES: u64 = 512 * 1024 * 1024;
    let url = direct_media_url(input)
        .ok_or("Enter a direct HTTPS link to an MP3, FLAC, MP4 or WebM file.")?;
    let name = Path::new(
        url.path_segments()
            .and_then(|mut parts| parts.next_back())
            .unwrap_or_default(),
    );
    let extension = name
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let stem: String = name
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Media")
        .chars()
        .take(100)
        .map(|ch| {
            if ch.is_alphanumeric() || matches!(ch, ' ' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|_| "Could not start the download.")?;
    let mut response = http
        .get(url.clone())
        .send()
        .await
        .map_err(|_| "Could not reach the media server.")?;
    if !response.status().is_success() {
        return Err("The link did not return a media file. Use its direct download URL.".into());
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_BYTES)
    {
        return Err("The download exceeds 512 MB.".into());
    }
    tokio::fs::create_dir_all(folder)
        .await
        .map_err(|error| error.to_string())?;
    let partial = folder.join(format!(".download-{}.part", rand::random::<u64>()));
    let result = async {
        let mut file = tokio::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&partial)
            .await
            .map_err(|error| error.to_string())?;
        let mut size = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "The download was interrupted.")?
        {
            size += chunk.len() as u64;
            if size > MAX_BYTES {
                return Err("The download exceeds 512 MB.".into());
            }
            file.write_all(&chunk)
                .await
                .map_err(|error| error.to_string())?;
        }
        file.flush().await.map_err(|error| error.to_string())?;
        drop(file);
        let source = partial.clone();
        let folder = folder.to_owned();
        let extension = extension.to_owned();
        tokio::task::spawn_blocking(move || {
            let target = next_path(&folder, &stem, &extension);
            validate_media(&source, &target).map_err(|error| error.to_string())?;
            fs::rename(source, target).map_err(|error| error.to_string())?;
            Ok(list(&folder))
        })
        .await
        .map_err(|error| error.to_string())?
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&partial).await;
    }
    result
}

fn open(path: &Path) -> Result<rodio::Decoder<BufReader<File>>, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    rodio::Decoder::try_from(file).map_err(|error| error.to_string())
}

struct LocalVolume(Arc<std::sync::atomic::AtomicU16>);

impl VolumeGetter for LocalVolume {
    fn attenuation_factor(&self) -> f64 {
        f64::from(self.0.load(Ordering::Relaxed)) / f64::from(u16::MAX)
    }
}

pub(crate) fn play(
    path: &Path,
    cancelled: &AtomicBool,
    volume: Arc<std::sync::atomic::AtomicU16>,
) -> Result<(), String> {
    // A replacement waits for the old sink to fade out before opening an output.
    static OUTPUT: Mutex<()> = Mutex::new(());
    let _output = OUTPUT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if cancelled.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut samples = rodio::source::UniformSourceIterator::new(open(path)?, 2, 44_100);
    let control = AudioControl::new(100);
    let mut sink = RodioSink::new(
        None,
        Arc::new(|_| {}),
        Box::new(LocalVolume(volume)),
        100,
        control,
    );
    let mut converter = Converter::new(None);
    let result = loop {
        if cancelled.load(Ordering::Relaxed) {
            break Ok(());
        }
        let samples: Vec<f64> = samples.by_ref().take(2048).map(f64::from).collect();
        if samples.is_empty() {
            break Ok(());
        }
        if let Err(error) = sink.write(AudioPacket::Samples(samples), &mut converter) {
            break Err(error.to_string());
        }
    };
    let _ = sink.stop();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_import_accepts_direct_files_only() {
        assert!(direct_media_url("https://example.com/media/track.mp3?token=test").is_some());
        assert!(direct_media_url("https://example.com/video.webm").is_some());
        assert!(direct_media_url("https://open.spotify.com/track/song.mp3").is_none());
        assert!(direct_media_url("https://www.youtube.com/watch?v=example").is_none());
        assert!(direct_media_url("file:///C:/song.flac").is_none());
        assert!(direct_media_url("https://user:secret@example.com/song.flac").is_none());
    }

    #[test]
    fn private_import_copies_playable_files_and_keeps_the_original() {
        let root =
            std::env::temp_dir().join(format!("spotifast-private-music-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let library = root.join("library");
        let source = root.join("Silence.mp3");
        let mut frame = [0; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0]);
        fs::write(&source, frame.repeat(6)).unwrap();
        assert_eq!(
            import(&library, &[source.clone(), root.join("absent.flac")]),
            1
        );
        let [copy] = list(&library).try_into().expect("one imported file");
        assert!(copy.starts_with(&library));
        assert_eq!(fs::read(&source).unwrap(), fs::read(&copy).unwrap());
        assert!(open(&copy).unwrap().next().is_some());
        let _ = fs::remove_file(copy);
        let _ = fs::remove_file(source);
        let _ = fs::remove_dir(library);
        let _ = fs::remove_dir(root);
    }
}
