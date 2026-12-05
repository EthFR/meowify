use std::time::Duration;

use egui::{
    Align, Frame, Layout, Margin, Rect, Sense, Stroke, Ui, ViewportBuilder, ViewportClass,
    ViewportCommand, ViewportId, WindowLevel, vec2,
};

use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::model::{Action, Dialog};
use crate::theme::{self, Icon};

use super::widgets::{self, SliderEvent, thin_slider};

pub(crate) fn show(app: &mut App, ctx: &egui::Context) {
    let parent = ctx.viewport_id();
    if matches!(app.dialog, Some(Dialog::ConfirmPlaylistDuplicates { .. })) {
        return_to_main(app, ctx, parent);
        return;
    }
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("artwork-mini-player"),
        ViewportBuilder::default()
            .with_title("Meowify Mini Player")
            .with_inner_size([336.0, 458.0])
            .with_min_inner_size([280.0, 360.0])
            .with_decorations(false)
            .with_taskbar(false)
            .with_window_level(WindowLevel::AlwaysOnTop),
        |ui, class| {
            if class == ViewportClass::EmbeddedWindow {
                contents(app, ui, parent, false);
            } else {
                if ui.input(|input| input.viewport().close_requested()) {
                    app.actions.push(Action::ToggleMiniPlayer);
                    return;
                }
                egui::CentralPanel::default()
                    .frame(
                        Frame::new()
                            .fill(app.palette.window)
                            .stroke(Stroke::new(1.0, app.palette.outline))
                            .inner_margin(Margin::same(11)),
                    )
                    .show(ui, |ui| contents(app, ui, parent, true));
            }
        },
    );
}

fn return_to_main(app: &mut App, ctx: &egui::Context, parent: ViewportId) {
    app.actions.push(Action::ToggleMiniPlayer);
    ctx.send_viewport_cmd_to(parent, ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd_to(parent, ViewportCommand::Focus);
}

fn contents(app: &mut App, ui: &mut Ui, parent: ViewportId, native: bool) {
    let palette = app.palette;
    theme::apply_local(ui, &palette);
    let now = app.now_playing();
    let locale = app.locale;
    let bar = ui.available_rect_before_wrap();
    if native {
        fastframe_titlebar::drag(
            ui,
            Rect::from_min_size(bar.min, vec2((bar.width() - 75.0).max(0.0), 30.0)),
        );
    }
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            ui.horizontal(|ui| {
                ui.add(Icon::Music.image(palette.accent, 14.0));
                theme::text(
                    ui,
                    gettext(locale, "Now playing"),
                    theme::semibold(13.0),
                    palette.text,
                );
            });
        },
        |ui| {
            let expand = theme::icon_button(
                ui,
                Icon::Expand,
                15.0,
                palette.secondary,
                palette.text,
                &gettext(locale, "Return to Meowify"),
            )
            .clicked();
            let close = theme::icon_button(
                ui,
                Icon::X,
                15.0,
                palette.secondary,
                palette.text,
                &gettext(locale, "Close mini player"),
            )
            .clicked();
            if expand {
                return_to_main(app, ui.ctx(), parent);
            } else if close {
                app.actions.push(Action::ToggleMiniPlayer);
            }
        },
    );

    ui.add_space(4.0);
    let height = if native {
        (ui.available_height() - 116.0).max(140.0)
    } else {
        260.0
    };
    let (art, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let cover = Rect::from_center_size(art.center(), egui::Vec2::splat(art.width().min(height)));
    widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "mini-player",
        now.as_ref()
            .and_then(|track| track.art_url.as_deref().or(track.art_small.as_deref())),
        cover,
        8.0,
    );
    ui.add_space(3.0);
    let action_start = app.actions.len();
    track_footer(app, ui, now.as_ref());
    if app.actions[action_start..].iter().any(|action| {
        matches!(
            action,
            Action::ShowDialog(_)
                | Action::Open(_)
                | Action::OpenSongDetails(_)
                | Action::OpenSongRadio { .. }
                | Action::NoteForSubject { .. }
                | Action::SetFocusTimer(Some(_))
        )
    }) {
        return_to_main(app, ui.ctx(), parent);
    }
    Frame::new()
        .fill(palette.panel)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            let width = ui.available_width();
            let spacing = ui.spacing().item_spacing.x;
            let controls_width = 36.0 + 2.0 * (18.0 + theme::ICON_BUTTON_PAD + 10.0);
            ui.horizontal(|ui| {
                ui.add_space(((width - controls_width) / 2.0 - spacing).max(0.0));
                transport(app, ui, now.as_ref(), &palette);
            });
            timeline(app, ui, now.as_ref(), &palette);
        });
    if now.as_ref().is_some_and(|track| track.playing) {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
        ui.ctx()
            .request_repaint_after_for(Duration::from_millis(200), parent);
    }
}

fn track_footer(app: &mut App, ui: &mut Ui, now: Option<&NowPlaying>) {
    let palette = app.palette;
    let locale = app.locale;
    let title = now.as_ref().map_or_else(
        || gettext(locale, "Nothing playing"),
        |track| track.title.as_str().into(),
    );
    let item = app.now_playing_item();
    let button_size = 18.0;
    let text_width = ui.available_width()
        - 2.0 * (button_size + theme::ICON_BUTTON_PAD + ui.spacing().item_spacing.x);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(text_width.max(0.0), 36.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(text_width.max(0.0));
                for (label, font, color) in [
                    (title.as_ref(), theme::semibold(15.0), palette.text),
                    (
                        now.map_or("", |track| track.subtitle.as_str()),
                        theme::regular(12.0),
                        palette.secondary,
                    ),
                ] {
                    ui.add(
                        egui::Label::new(egui::RichText::new(label).font(font).color(color))
                            .truncate(),
                    )
                    .on_hover_text(label);
                }
            },
        );
        ui.push_id(item.as_ref().map(|item| item.uri()), |ui| {
            ui.add_enabled_ui(item.is_some(), |ui| {
                let add = theme::icon_button(
                    ui,
                    Icon::ListPlus,
                    button_size,
                    palette.secondary,
                    palette.text,
                    &gettext(locale, "Add to playlist"),
                );
                let more = theme::icon_button(
                    ui,
                    Icon::Ellipsis,
                    button_size,
                    palette.secondary,
                    palette.text,
                    &gettext(locale, "More"),
                );
                if let Some(item) = item.as_ref() {
                    let query_id = add.id.with("playlist-query");
                    let picker = egui::Popup::menu(&add)
                        .align(egui::RectAlign::TOP_END)
                        .frame(widgets::menu_frame(&palette))
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            widgets::draw_playlist_picker(
                                ui,
                                app,
                                std::slice::from_ref(item),
                                query_id,
                            )
                        });
                    if picker.is_none() {
                        ui.data_mut(|data| data.remove::<(u64, String)>(query_id));
                    }
                    egui::Popup::menu(&more)
                        .align(egui::RectAlign::TOP_END)
                        .frame(widgets::menu_frame(&palette))
                        .show(|ui| {
                            let context = app.editable_context_playlist();
                            widgets::item_menu(ui, app, item, context.as_ref(), None);
                        });
                }
            });
        });
    });
}

fn transport(app: &mut App, ui: &mut Ui, now: Option<&NowPlaying>, palette: &theme::Palette) {
    let playing = now.is_some_and(|track| track.playing);
    ui.add_enabled_ui(now.is_some_and(|track| track.can_control), |ui| {
        let locale = app.locale;
        ui.spacing_mut().item_spacing.x = 10.0;
        if theme::icon_button(
            ui,
            Icon::SkipBackFilled,
            18.0,
            palette.secondary,
            palette.text,
            &gettext(locale, "Previous"),
        )
        .clicked()
        {
            app.actions.push(Action::Previous);
        }
        if now.is_some_and(|track| track.loading) || app.any_play_pending() {
            theme::circle_spinner(
                ui,
                36.0,
                palette.text,
                palette.window,
                &gettext(locale, "Loading…"),
            );
        } else if theme::circle_button(
            ui,
            if playing {
                Icon::PauseFilled
            } else {
                Icon::PlayFilled
            },
            36.0,
            palette.text,
            if palette.dark {
                egui::Color32::WHITE
            } else {
                palette.text
            },
            palette.window,
            &gettext(locale, if playing { "Pause" } else { "Play" }),
        )
        .clicked()
        {
            app.actions.push(Action::TogglePlay);
        }
        if theme::icon_button(
            ui,
            Icon::SkipForwardFilled,
            18.0,
            palette.secondary,
            palette.text,
            &gettext(locale, "Next"),
        )
        .clicked()
        {
            app.actions.push(Action::Next);
        }
    });
}

fn timeline(app: &mut App, ui: &mut Ui, now: Option<&NowPlaying>, palette: &theme::Palette) {
    let duration = now.map_or(0, |track| track.duration_ms);
    let position = now.map_or(0, |track| track.position_ms).min(duration);
    let shown = app
        .seek_preview
        .map_or(position, |value| (value * duration as f32) as u32);
    let elapsed = crate::util::format_duration_ms(shown);
    let total = crate::util::format_duration_ms(duration);
    let font = theme::regular(11.5);
    let slider_width = ui.available_width()
        - 2.0 * ui.spacing().item_spacing.x
        - [&elapsed, &total]
            .into_iter()
            .map(|time| {
                ui.painter()
                    .layout_no_wrap(time.clone(), font.clone(), palette.secondary)
                    .size()
                    .x
            })
            .sum::<f32>();
    ui.horizontal(|ui| {
        let id = ui.make_persistent_id("mini-player-seek");
        theme::text(ui, elapsed, font.clone(), palette.secondary);
        ui.add_enabled_ui(
            duration > 0 && now.is_some_and(|track| track.can_control),
            |ui| match thin_slider(
                ui,
                palette,
                id,
                &gettext(app.locale, "Playback position (%)"),
                position as f32 / duration.max(1) as f32,
                slider_width.max(0.0),
                None,
            ) {
                SliderEvent::Dragging(value) => app.seek_preview = Some(value),
                SliderEvent::Committed(value) => {
                    app.seek_preview = None;
                    app.actions
                        .push(Action::Seek((value * duration as f32) as u32));
                }
                SliderEvent::None => {}
            },
        );
        theme::text(ui, total, font, palette.secondary);
    });
}
