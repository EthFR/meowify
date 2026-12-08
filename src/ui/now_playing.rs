//! Docked playback details and a compact view.

use egui::{CornerRadius, Frame, Margin, Vec2};

use crate::app::App;
use crate::i18n::{gettext, pgettext};
use crate::model::{Action, Page};
use crate::settings::NowPlayingWidget;
use crate::theme::{self, Icon};

use super::widgets;

pub(super) fn timer_text(deadline: std::time::Instant) -> String {
    let seconds = deadline
        .saturating_duration_since(std::time::Instant::now())
        .as_millis()
        .div_ceil(1000);
    crate::util::format_duration_ms((seconds * 1000).min(u32::MAX.into()) as u32)
}

pub(super) fn focus(app: &mut App, ui: &mut egui::Ui, deadline: std::time::Instant) {
    let palette = theme::Palette::dark();
    let now = app.now_playing().filter(|_| app.private_playing.is_none());
    let local_title = app.private_playing.as_ref().map(|(path, _)| {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    egui::CentralPanel::default()
        .frame(Frame::new().inner_margin(Margin::symmetric(30, 16)))
        .show(ui, |ui| {
            theme::apply_local(ui, &palette);
            let room = ui.available_size();
            ui.add_space(theme::titlebar_inset(ui.ctx()));
            theme::text(
                ui,
                gettext(app.locale, "Focus mode"),
                theme::bold(16.0),
                palette.text,
            );
            ui.add_space(20.0);
            if app.show_focus_lyrics {
                ui.horizontal_wrapped(|ui| {
                    theme::text(ui, timer_text(deadline), theme::bold(32.0), palette.text);
                    focus_controls(app, ui, &palette);
                    if matches!(app.lyrics, crate::model::Loadable::Loaded(Some(_)))
                        && !app.lyrics_following
                        && theme::pill_button(
                            ui,
                            &palette,
                            &pgettext(app.locale, "lyrics", "Follow"),
                            false,
                        )
                        .clicked()
                    {
                        app.actions.push(Action::FollowLyrics);
                    }
                });
                ui.add_space(12.0);
                focus_lyrics(app, ui, now.as_ref(), &palette);
                return;
            }
            let countdown = |app: &mut App, ui: &mut egui::Ui| {
                let font = if room.x >= 800.0 { 86.0 } else { 56.0 };
                theme::text(ui, timer_text(deadline), theme::bold(font), palette.text);
                if let Some(title) = &local_title {
                    theme::text(ui, title, theme::bold(20.0), palette.text);
                }
                ui.add_space(18.0);
                ui.horizontal_wrapped(|ui| focus_controls(app, ui, &palette));
            };
            if let Some(now) = now.as_ref().filter(|_| room.x >= 800.0 && room.y >= 410.0) {
                let cover = (room.x * 0.38).min(room.y - 155.0).min(470.0);
                let spacing = 48.0;
                let left = ((room.x - (2.0 * cover + spacing)) / 2.0).max(0.0);
                ui.add_space(((room.y - cover - 125.0) / 2.0).max(0.0));
                ui.horizontal(|ui| {
                    ui.add_space(left);
                    ui.vertical(|ui| {
                        ui.set_width(cover);
                        art(app, ui, now.art_url.as_deref(), cover);
                        ui.add_space(10.0);
                        track_details(&palette, ui, now, 22.0);
                    });
                    ui.add_space(spacing);
                    ui.vertical(|ui| {
                        ui.set_width(cover);
                        ui.add_space((cover * 0.28).max(20.0));
                        countdown(app, ui);
                    });
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("focus-mode")
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            if let Some(now) = &now {
                                let cover = (room.y - 270.0).clamp(0.0, 235.0).min(room.x);
                                if cover >= 50.0 {
                                    art(app, ui, now.art_url.as_deref(), cover);
                                    ui.add_space(8.0);
                                }
                                track_details(&palette, ui, now, 18.0);
                            }
                            countdown(app, ui);
                        });
                    });
            }
        });
}

fn focus_controls(app: &mut App, ui: &mut egui::Ui, palette: &theme::Palette) {
    if theme::pill_button(ui, palette, &gettext(app.locale, "End focus"), false).clicked() {
        app.actions.push(Action::SetFocusTimer(None));
    }
    let label = if app.show_focus_lyrics {
        "Hide live lyrics"
    } else {
        "Live lyrics"
    };
    if theme::soft_button(
        ui,
        palette,
        Some(Icon::Mic),
        &gettext(app.locale, label),
        app.show_focus_lyrics,
    )
    .clicked()
    {
        app.actions.push(Action::ToggleFocusLyrics);
    }
    let queue_label = if app.show_queue_panel {
        gettext(app.locale, "Hide queue")
    } else {
        gettext(app.locale, "Show queue")
    };
    if theme::soft_button(
        ui,
        palette,
        Some(Icon::ListEnd),
        &queue_label,
        app.show_queue_panel,
    )
    .clicked()
    {
        if !app.show_queue_panel {
            app.actions
                .push(Action::SetQueueTab(crate::model::QueueTab::Queue));
        }
        app.actions.push(Action::ToggleQueuePanel);
    }
}

fn focus_lyrics(
    app: &mut App,
    ui: &mut egui::Ui,
    now: Option<&crate::app::NowPlaying>,
    palette: &theme::Palette,
) {
    if let Some(now) = now {
        let area = ui.available_rect_before_wrap();
        if area.width() >= 700.0 && area.height() >= 300.0 {
            let cover = (area.width() * 0.38).min(area.height() - 55.0).min(520.0);
            let gap = 42.0;
            let lyrics_width = (area.width() - cover - gap).min(640.0);
            let left = area.center().x - (cover + gap + lyrics_width) * 0.5;
            let top = area.center().y - (cover + 55.0) * 0.5;
            let cover_rect =
                egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(cover, cover + 55.0));
            let mut artwork = ui.new_child(egui::UiBuilder::new().max_rect(cover_rect));
            art(app, &mut artwork, now.art_url.as_deref(), cover);
            artwork.add_space(10.0);
            track_details(palette, &mut artwork, now, 22.0);
            let lyrics_rect = egui::Rect::from_min_size(
                egui::pos2(cover_rect.right() + gap, area.top()),
                egui::vec2(lyrics_width, area.height()),
            );
            let mut lyrics = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("focus-lyrics")
                    .max_rect(lyrics_rect),
            );
            super::lyrics::focus_contents(app, &mut lyrics, Some(now));
            return;
        }
        ui.horizontal(|ui| {
            art(app, ui, now.art_url.as_deref(), 48.0);
            ui.vertical(|ui| track_details(palette, ui, now, 18.0));
        });
        ui.add_space(12.0);
    }
    ui.push_id("focus-lyrics", |ui| {
        super::lyrics::focus_contents(app, ui, now)
    });
}

pub(super) fn widget_label(
    locale: crate::i18n::Locale,
    widget: NowPlayingWidget,
) -> std::borrow::Cow<'static, str> {
    gettext(
        locale,
        match widget {
            NowPlayingWidget::Video => "Video & Song DNA",
            NowPlayingWidget::Lyrics => "Lyrics preview",
            NowPlayingWidget::Artist => "Artist",
            NowPlayingWidget::Queue => "Next in queue",
            NowPlayingWidget::Album => "Album",
            NowPlayingWidget::Jam => "Spotify Jam",
            NowPlayingWidget::Mix => "Playlist Mix",
        },
    )
}

pub(super) fn visible(app: &App) -> bool {
    app.show_now_playing_panel
        && app.private_playing.is_none()
        && app.now_playing().is_some_and(|now| !now.resuming)
}

pub(super) fn show(app: &mut App, ui: &mut egui::Ui) {
    let mut open = visible(app);
    let visible = open;
    let palette = app.palette;
    let locale = app.locale;
    let compact = app.now_playing_compact;
    let width = if compact { 244.0 } else { 312.0 };
    egui::Panel::right("now-playing-panel")
        .resizable(false)
        .exact_size(width)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::same(14)),
        )
        .show_collapsible(ui, &mut open, |ui| {
            if !visible {
                ui.disable();
            }
            let controls =
                super::window_controls_reservation(ui.ctx(), false, true, ui.available_width());
            if !compact {
                paint_art_glow(app, ui);
            }
            ui.add_space(controls.lyrics_top);
            egui::Sides::new().shrink_left().show(
                ui,
                |ui| {
                    theme::text(
                        ui,
                        gettext(locale, "Now playing"),
                        theme::bold(16.0),
                        palette.text,
                    );
                },
                |ui| {
                    if theme::icon_button(
                        ui,
                        if compact { Icon::Expand } else { Icon::Minus },
                        17.0,
                        palette.secondary,
                        palette.text,
                        &if compact {
                            gettext(locale, "Expand Now Playing")
                        } else {
                            gettext(locale, "Minimize Now Playing")
                        },
                    )
                    .clicked()
                    {
                        app.actions.push(Action::ToggleNowPlayingCompact);
                    }
                    if theme::icon_button(
                        ui,
                        Icon::X,
                        17.0,
                        palette.secondary,
                        palette.text,
                        &gettext(locale, "Hide Now Playing"),
                    )
                    .clicked()
                    {
                        app.actions.push(Action::ToggleNowPlayingPanel);
                    }
                },
            );
            let Some(now) = app.now_playing() else { return };
            ui.add_space(10.0);
            egui::ScrollArea::vertical()
                .id_salt("now-playing-details")
                .show(ui, |ui| {
                    if compact {
                        ui.horizontal(|ui| {
                            art(app, ui, now.art_url.as_deref(), 48.0);
                            ui.vertical(|ui| details(app, ui, &now));
                        });
                        return;
                    }
                    let size = ui.available_width().max(0.0);
                    art(app, ui, now.art_url.as_deref(), size);
                    ui.add_space(14.0);
                    egui::Sides::new().shrink_left().show(
                        ui,
                        |ui| track_details(&palette, ui, &now, 24.0),
                        |ui| {
                            if !now.is_episode {
                                let saved = app.is_saved(&now.uri).unwrap_or(false);
                                let response = theme::icon_button(
                                    ui,
                                    if saved {
                                        Icon::HeartFilled
                                    } else {
                                        Icon::Heart
                                    },
                                    17.0,
                                    if saved {
                                        palette.accent
                                    } else {
                                        palette.secondary
                                    },
                                    palette.text,
                                    &gettext(
                                        locale,
                                        if saved {
                                            "Remove from Liked Songs"
                                        } else {
                                            "Save to Liked Songs"
                                        },
                                    ),
                                );
                                if response.clicked() {
                                    app.actions.push(Action::ToggleSaved(now.uri.clone()));
                                }
                            }
                        },
                    );
                    let mut entries = app.settings.now_playing_widgets.clone();
                    entries.sort_by_key(|entry| std::cmp::Reverse(entry.weight));
                    for entry in entries {
                        draw_widget(app, ui, &now, entry.widget);
                    }
                });
        });
}

fn paint_art_glow(app: &App, ui: &egui::Ui) {
    let Some(tint) = app.now_playing_tint() else {
        return;
    };
    let area = ui.max_rect().expand(14.0);
    let rect = egui::Rect::from_min_size(
        area.min,
        Vec2::new(area.width(), area.height().clamp(0.0, 360.0)),
    );
    let top = egui::Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 80);
    let bottom = egui::Color32::TRANSPARENT;
    let mut fade = egui::Mesh::default();
    fade.colored_vertex(rect.left_top(), top);
    fade.colored_vertex(rect.right_top(), top);
    fade.colored_vertex(rect.right_bottom(), bottom);
    fade.colored_vertex(rect.left_bottom(), bottom);
    fade.add_triangle(0, 1, 2);
    fade.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(fade));
}

fn draw_widget(
    app: &mut App,
    ui: &mut egui::Ui,
    now: &crate::app::NowPlaying,
    widget: NowPlayingWidget,
) {
    let palette = app.palette;
    let locale = app.locale;
    match widget {
        NowPlayingWidget::Video => {
            if widget_button(
                app,
                ui,
                Icon::ListVideo,
                &gettext(locale, "Find music video / Song DNA"),
            ) {
                app.actions.push(Action::Open(Page::SpotifyVideos));
            }
            if (now.uri.starts_with("spotify:track:") || now.uri.starts_with("spotify:episode:"))
                && widget_button(
                    app,
                    ui,
                    Icon::ExternalLink,
                    &gettext(locale, "Open in Spotify"),
                )
            {
                app.actions.push(Action::OpenInSpotify(now.uri.clone()));
            }
        }
        NowPlayingWidget::Lyrics => {
            if app.lyrics_uri.as_deref() == Some(now.uri.as_str())
                && let Some(lyrics) = app.lyrics.get().and_then(Option::as_ref)
                && !lyrics.instrumental
            {
                ui.add_space(10.0);
                let start = lyrics.active_line(now.position_ms).unwrap_or(0);
                Frame::new()
                    .fill(palette.surface)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        theme::text(
                            ui,
                            gettext(locale, "Lyrics preview"),
                            theme::semibold(14.0),
                            palette.secondary,
                        );
                        for line in lyrics
                            .lines
                            .iter()
                            .skip(start)
                            .filter(|line| !line.text.trim().is_empty())
                            .take(2)
                        {
                            ui.label(&line.text);
                        }
                    });
            }
        }
        NowPlayingWidget::Artist => {
            if let Some(artist) = now.artists.first().filter(|artist| artist.id.is_some()) {
                ui.add_space(10.0);
                Frame::new()
                    .fill(palette.surface)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        theme::text(
                            ui,
                            gettext(locale, "Artist"),
                            theme::semibold(14.0),
                            palette.secondary,
                        );
                        if theme::link(ui, &artist.name, theme::bold(16.0), palette.text).clicked()
                            && let Some(id) = &artist.id
                        {
                            app.actions.push(Action::Open(Page::Artist(id.clone())));
                        }
                    });
            }
        }
        NowPlayingWidget::Queue => {
            if let Some(next) = app.queue.get().and_then(|queue| queue.queue.first()) {
                ui.add_space(10.0);
                let name = next.name().to_owned();
                let cover = app.item_image(next, app.art_px(48.0));
                Frame::new()
                    .fill(palette.surface)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::Sides::new().shrink_left().show(
                            ui,
                            |ui| {
                                theme::text(
                                    ui,
                                    gettext(locale, "Next in queue"),
                                    theme::semibold(14.0),
                                    palette.text,
                                );
                            },
                            |ui| {
                                if theme::link(
                                    ui,
                                    gettext(locale, "Open queue"),
                                    theme::medium(12.0),
                                    palette.secondary,
                                )
                                .clicked()
                                {
                                    app.actions.push(Action::ToggleQueuePanel);
                                }
                            },
                        );
                        ui.horizontal(|ui| {
                            art(app, ui, cover.as_deref(), 48.0);
                            ui.add(egui::Label::new(name).truncate());
                        });
                    });
            }
        }
        NowPlayingWidget::Album => {
            if let Some(id) = &now.album_id
                && widget_button(app, ui, Icon::Music, &now.album_name)
            {
                app.actions.push(Action::Open(Page::Album(id.clone())));
            }
        }
        NowPlayingWidget::Jam => {
            if widget_button(app, ui, Icon::Users, &gettext(locale, "Spotify Jam guide")) {
                app.actions.push(Action::OpenUrl(
                    "https://support.spotify.com/us/article/jam/".into(),
                ));
            }
        }
        NowPlayingWidget::Mix => {
            if let Some(context) = app.playing_context_uri()
                && let Some(id) = context.strip_prefix("spotify:playlist:")
                && widget_button(app, ui, Icon::AudioLines, &widget_label(locale, widget))
            {
                let name = app
                    .playlist_pages
                    .get(id)
                    .and_then(|page| page.playlist.get())
                    .map(|playlist| playlist.name.clone())
                    .unwrap_or_else(|| widget_label(locale, widget).into_owned());
                app.actions.push(Action::OpenPlaylistMix {
                    id: id.into(),
                    name,
                });
            }
        }
    }
}

fn widget_button(app: &App, ui: &mut egui::Ui, icon: Icon, label: &str) -> bool {
    ui.add_space(8.0);
    theme::soft_button(ui, &app.palette, Some(icon), label, false).clicked()
}

fn art(app: &App, ui: &mut egui::Ui, url: Option<&str>, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    widgets::paint_cover(
        ui,
        &app.palette,
        url,
        rect,
        10.0,
        Icon::Music,
        Some(app.backend.art()),
    );
}

fn details(app: &App, ui: &mut egui::Ui, now: &crate::app::NowPlaying) {
    track_details(&app.palette, ui, now, 18.0);
}

fn track_details(
    palette: &theme::Palette,
    ui: &mut egui::Ui,
    now: &crate::app::NowPlaying,
    font_size: f32,
) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(&now.title)
                .font(theme::bold(font_size))
                .color(palette.text),
        )
        .wrap(),
    );
    theme::subtle(ui, palette, &now.subtitle);
}
