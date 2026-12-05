//! Files and playback that stay on this computer, independent of Spotify.

use std::fs::{self, File};
use std::io::{self, BufReader};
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

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("mp3") || extension.eq_ignore_ascii_case("flac")
        })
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
            "Expected an MP3 or FLAC file",
        ));
    }
    open(source).map_err(io::Error::other)?;
    fs::create_dir_all(folder)?;
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let extension = source.extension().unwrap_or_default().to_string_lossy();
    let target = (0..)
        .map(|index| {
            if index == 0 {
                folder.join(format!("{stem}.{extension}"))
            } else {
                folder.join(format!("{stem} ({index}).{extension}"))
            }
        })
        .find(|path| !path.exists())
        .unwrap();
    let partial = target.with_extension("part");
    let result = fs::copy(source, &partial).and_then(|_| fs::rename(&partial, target));
    if result.is_err() {
        let _ = fs::remove_file(partial);
    }
    result
}

fn open(path: &Path) -> Result<rodio::Decoder<BufReader<File>>, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    rodio::Decoder::try_from(file).map_err(|error| error.to_string())
}

struct LocalVolume(f64);

impl VolumeGetter for LocalVolume {
    fn attenuation_factor(&self) -> f64 {
        self.0
    }
}

pub(crate) fn play(path: &Path, cancelled: &AtomicBool, volume: u16) -> Result<(), String> {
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
        Box::new(LocalVolume(f64::from(volume) / f64::from(u16::MAX))),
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
