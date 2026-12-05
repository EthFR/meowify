//! Versioned local manifests for declarative Spotifast extensions.

use serde::{Deserialize, Serialize};

use crate::settings::{NowPlayingWidget, NowPlayingWidgetWeight, TIMER_MINUTES};

pub(crate) const MAX_EXTENSIONS: usize = 32;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    pub sdk_version: u32,
    pub id: String,
    pub name: String,
    pub now_playing: Option<Vec<NowPlayingWidgetWeight>>,
    pub focus_minutes: Option<u32>,
    pub sleep_minutes: Option<u32>,
}

impl Extension {
    pub(crate) fn parse(manifest: &str) -> Result<Self, &'static str> {
        if manifest.len() > 8192 {
            return Err("Extension manifests must be 8 KB or smaller.");
        }
        let extension: Self =
            serde_json::from_str(manifest).map_err(|_| "Invalid extension manifest.")?;
        extension.validate()?;
        Ok(extension)
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.sdk_version != 1 {
            return Err("This extension requires a different SDK version.");
        }
        if self.id.is_empty()
            || self.id.len() > 64
            || !self.id.bytes().all(|ch| {
                ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, b'.' | b'-')
            })
            || self.name.trim().is_empty()
            || self.name.chars().count() > 80
            || self.name.chars().any(char::is_control)
        {
            return Err("Use a valid extension ID and a name of up to 80 characters.");
        }
        if self.now_playing.is_none()
            && self.focus_minutes.is_none()
            && self.sleep_minutes.is_none()
        {
            return Err("The extension must configure at least one setting.");
        }
        if [self.focus_minutes, self.sleep_minutes]
            .into_iter()
            .flatten()
            .any(|minutes| !TIMER_MINUTES.contains(&minutes))
        {
            return Err("Timer durations must be from 1 to 240 minutes.");
        }
        if let Some(entries) = &self.now_playing {
            if entries.len() > NowPlayingWidget::ALL.len()
                || entries.iter().enumerate().any(|(index, entry)| {
                    !(1..=100).contains(&entry.weight)
                        || entries[..index]
                            .iter()
                            .any(|prior| prior.widget == entry.widget)
                })
            {
                return Err("Use each widget once with a weight from 1 to 100.");
            }
        }
        Ok(())
    }

    pub(crate) fn apply(&self, settings: &mut crate::settings::Settings) {
        if let Some(widgets) = &self.now_playing {
            settings.now_playing_widgets.clone_from(widgets);
        }
        if let Some(minutes) = self.focus_minutes {
            settings.focus_minutes = minutes;
        }
        if let Some(minutes) = self.sleep_minutes {
            settings.sleep_minutes = minutes;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documented_manifest_applies_only_configured_preferences() {
        let extension = Extension::parse(include_str!("../contrib/sdk/focus-desk.json")).unwrap();
        let mut settings = crate::settings::Settings::default();
        let sleep = settings.sleep_minutes;
        extension.apply(&mut settings);
        assert_eq!(settings.focus_minutes, 45);
        assert_eq!(settings.sleep_minutes, sleep);
        assert_eq!(
            settings.now_playing_widgets[0].widget,
            NowPlayingWidget::Queue
        );
    }

    #[test]
    fn manifest_rejects_scripts_unknown_versions_and_duplicate_widgets() {
        for fragment in [
            r#""sdk_version":2,"focus_minutes":25"#,
            r#""sdk_version":1,"focus_minutes":25,"script":"example.js""#,
            r#""sdk_version":1,"sleep_minutes":241"#,
            r#""sdk_version":1,"now_playing":[{"widget":"video","weight":90},{"widget":"video","weight":15}]"#,
        ] {
            let manifest = format!(r#"{{"id":"example","name":"Example",{fragment}}}"#);
            assert!(Extension::parse(&manifest).is_err());
        }
    }

    #[test]
    fn documented_theme_loads_in_the_native_palette_parser() {
        let palette: crate::theme::Palette =
            fastframe_theme::parse_palette(include_str!("../contrib/sdk/after-hours.json"))
                .unwrap();
        assert!(palette.dark);
        assert_eq!(palette.accent, egui::Color32::from_rgb(180, 165, 255));
    }
}
