//! Local transition processing for playlist playback.

use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub(crate) struct Draft {
    pub id: String,
    pub name: String,
    pub settings: Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, from = "StoredMix")]
pub struct Settings {
    pub volume: Preset,
    pub eq: Eq,
    pub filter: Filter,
    pub effects: Effect,
    pub looping: Loop,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredMix {
    Options(Options),
    Volume(Preset),
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Options {
    volume: Preset,
    eq: Eq,
    filter: Filter,
    effects: Effect,
    looping: Loop,
}

impl From<StoredMix> for Settings {
    fn from(value: StoredMix) -> Self {
        match value {
            StoredMix::Volume(volume) => Self {
                volume,
                ..Self::default()
            },
            StoredMix::Options(Options {
                volume,
                eq,
                filter,
                effects,
                looping,
            }) => Self {
                volume,
                eq,
                filter,
                effects,
                looping,
            },
        }
    }
}

macro_rules! choices {
    ($name:ident, $default:ident, $label:literal $(, $item:ident, $text:literal)+) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            #[default]
            $default,
            $($item),+
        }
        impl $name {
            pub const ALL: &[Self] = &[Self::$default, $(Self::$item),+];

            pub fn label(self, locale: crate::i18n::Locale) -> std::borrow::Cow<'static, str> {
                match self {
                    Self::$default => crate::i18n::gettext(locale, $label),
                    $(Self::$item => crate::i18n::gettext(locale, $text)),+
                }
            }
        }
    };
}

choices!(
    Eq,
    None,
    "None",
    BassSwap,
    "Bass swap",
    TrebleDip,
    "Treble dip"
);
choices!(
    Filter,
    None,
    "None",
    LowPass,
    "Low-pass sweep",
    HighPass,
    "High-pass sweep"
);
choices!(Effect, None, "None", Echo, "Echo", Pulse, "Pulse");
choices!(
    Loop,
    None,
    "None",
    Short,
    "125 ms intro repeat",
    Long,
    "250 ms intro repeat"
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    #[default]
    Off,
    Auto,
    Fade,
    FadeIn,
    FadeOut,
}

impl Preset {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Auto,
        Self::Fade,
        Self::FadeIn,
        Self::FadeOut,
    ];

    pub fn label(self, locale: crate::i18n::Locale) -> std::borrow::Cow<'static, str> {
        let text = match self {
            Self::Off => "Off",
            Self::Auto => "Auto",
            Self::Fade => "Fade in / fade out",
            Self::FadeIn => "Fade in / cut out",
            Self::FadeOut => "Cut in / fade out",
        };
        crate::i18n::gettext(locale, text)
    }

    fn fades(self, rate: u64) -> (u64, u64) {
        match self {
            Self::Off => (0, 0),
            Self::Auto => (rate, rate * 2),
            Self::Fade => (rate * 3, rate * 3),
            Self::FadeIn => (rate * 3, 0),
            Self::FadeOut => (0, rate * 3),
        }
    }

    /// The outgoing and incoming volume at equal distances from the cut.
    pub(crate) fn preview(self, offset_ms: u64) -> (f32, f32) {
        let (fade_in, fade_out) = self.fades(1000);
        (
            volume_gain(offset_ms, fade_out),
            volume_gain(offset_ms, fade_in),
        )
    }
}

fn volume_gain(frames: u64, fade: u64) -> f32 {
    if frames >= fade {
        1.0
    } else {
        let part = frames as f32 / fade as f32;
        part * part * (3.0 - 2.0 * part)
    }
}

#[derive(Default)]
pub(crate) struct Playback {
    pub settings: Settings,
    duration_ms: u32,
    loaded_position: Option<u32>,
    frame: u64,
    low: [f32; 2],
    filtered: [f32; 2],
    echo: Vec<[f32; 2]>,
    intro: Vec<[f32; 2]>,
}

impl Playback {
    pub fn loading(&mut self, position_ms: u32) {
        self.loaded_position = Some(position_ms);
    }

    pub fn start(&mut self, duration_ms: u32, sample_rate: u32) {
        self.duration_ms = duration_ms;
        let start = self.loaded_position.take().unwrap_or_default();
        self.seek(start, sample_rate);
    }

    pub fn seek(&mut self, position_ms: u32, sample_rate: u32) {
        self.frame = u64::from(position_ms) * u64::from(sample_rate) / 1000;
        self.low = [0.0; 2];
        self.filtered = [0.0; 2];
        self.echo.clear();
        self.intro.clear();
    }

    pub fn apply(&mut self, samples: &mut [f32], channels: usize, sample_rate: u32) {
        let total = u64::from(self.duration_ms) * u64::from(sample_rate) / 1000;
        let rate = u64::from(sample_rate);
        let (fade_in, fade_out) = self.settings.volume.fades(rate);
        if total > 0 && channels == 2 && self.settings != Settings::default() {
            let edge = (rate * 3).min(total / 2);
            let echo_frames = (rate / 6).max(1) as usize;
            if self.settings.effects == Effect::Echo && self.echo.len() != echo_frames {
                self.echo.resize(echo_frames, [0.0; 2]);
            }
            let loop_frames = match self.settings.looping {
                Loop::None => 0,
                Loop::Short => rate / 8,
                Loop::Long => rate / 4,
            }
            .min(total / 4) as usize;
            for (index, frame) in samples.chunks_exact_mut(channels).enumerate() {
                let position = self.frame + index as u64;
                let remaining = total.saturating_sub(position);
                let distance = position.min(remaining);
                let amount = 1.0 - volume_gain(distance, edge);
                let level = volume_gain(position, fade_in.min(total / 2))
                    * volume_gain(remaining, fade_out.min(total / 2));
                let input = [frame[0], frame[1]];
                let loop_position = position as usize;
                if self.intro.len() == loop_position && loop_position < loop_frames {
                    self.intro.push(input);
                }
                let repeat = (loop_frames != 0
                    && self.intro.len() == loop_frames
                    && (loop_frames..loop_frames * 3).contains(&loop_position))
                .then(|| self.intro[loop_position % loop_frames]);
                for (channel, sample) in frame.iter_mut().enumerate() {
                    let mut value = input[channel];
                    if let Some(repeat) = repeat {
                        let phase = (loop_position % loop_frames) as f32 / loop_frames as f32;
                        let blend = (std::f32::consts::PI * phase).sin().powi(2) * 0.8;
                        value += (repeat[channel] - value) * blend;
                    }
                    self.low[channel] += (value - self.low[channel]) * 0.022;
                    value -= match self.settings.eq {
                        Eq::None => 0.0,
                        Eq::BassSwap => self.low[channel] * amount * 0.85,
                        Eq::TrebleDip => (value - self.low[channel]) * amount * 0.55,
                    };
                    self.filtered[channel] +=
                        (value - self.filtered[channel]) * (0.55 - 0.51 * amount);
                    value = match self.settings.filter {
                        Filter::None => value,
                        Filter::LowPass => value + (self.filtered[channel] - value) * amount,
                        Filter::HighPass => value - self.filtered[channel] * amount * 0.9,
                    };
                    match self.settings.effects {
                        Effect::None => {}
                        Effect::Echo => {
                            let slot = &mut self.echo[position as usize % echo_frames][channel];
                            let dry = value;
                            let wet = amount * 0.25;
                            value = dry * (1.0 - wet) + *slot * wet;
                            *slot = dry;
                        }
                        Effect::Pulse => {
                            let phase =
                                4.0 * std::f32::consts::TAU * position as f32 / sample_rate as f32;
                            value *= 1.0 - amount * 0.28 * (1.0 - phase.cos()) / 2.0;
                        }
                    }
                    *sample = (value * level).clamp(-1.0, 1.0);
                }
            }
        }
        self.frame += (samples.len() / channels) as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_sided_fades_leave_the_other_end_alone() {
        let mut playback = Playback {
            settings: Settings {
                volume: Preset::FadeIn,
                ..Settings::default()
            },
            ..Playback::default()
        };
        playback.start(12_000, 4);
        let mut samples = [1.0; 2];
        playback.apply(&mut samples, 2, 4);
        assert_eq!(samples, [0.0; 2]);
        playback.seek(11_750, 4);
        samples.fill(1.0);
        playback.apply(&mut samples, 2, 4);
        assert_eq!(samples, [1.0; 2]);
        playback.settings.volume = Preset::FadeOut;
        playback.seek(11_750, 4);
        playback.apply(&mut samples, 2, 4);
        assert!(samples[0] < 0.1);
        assert_eq!(samples[0], samples[1]);
    }

    #[test]
    fn old_volume_only_presets_still_load() {
        let settings: Settings = serde_json::from_str("\"fade_in\"").unwrap();
        assert_eq!(
            settings,
            Settings {
                volume: Preset::FadeIn,
                ..Settings::default()
            }
        );
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    }
}
