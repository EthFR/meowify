use std::time::Duration;

use egui::{
    Align, Color32, Frame, Layout, Margin, Rect, Sense, Ui, UiBuilder, ViewportBuilder,
    ViewportClass, ViewportCommand, ViewportId, WindowLevel, pos2, vec2,
};

use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::model::Action;
use crate::theme::{self, Icon};

pub(crate) fn show(app: &mut App, ctx: &egui::Context) {
    let parent = ctx.viewport_id();
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("artwork-mini-player"),
        ViewportBuilder::default()
            .with_title("Meowify Mini Player")
            .with_inner_size([336.0, 406.0])
            .with_min_inner_size([280.0, 330.0])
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
                            .fill(theme::Palette::dark().window)
                            .inner_margin(Margin::same(10)),
                    )
                    .show(ui, |ui| contents(app, ui, parent, true));
            }
        },
    );
}

fn contents(app: &mut App, ui: &mut Ui, parent: ViewportId, native: bool) {
    let palette = theme::Palette::dark();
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
        |ui| theme::text(ui, "Meowify", theme::semibold(13.0), palette.text),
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
            if expand || close {
                app.actions.push(Action::ToggleMiniPlayer);
                if expand && native {
                    ui.ctx()
                        .send_viewport_cmd_to(parent, ViewportCommand::Minimized(false));
                    ui.ctx()
                        .send_viewport_cmd_to(parent, ViewportCommand::Focus);
                }
            }
        },
    );

    let height = if native {
        (ui.available_height() - 64.0).max(200.0)
    } else {
        290.0
    };
    let (art, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    super::widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "mini-player",
        now.as_ref()
            .and_then(|track| track.art_url.as_deref().or(track.art_small.as_deref())),
        art,
        10.0,
    );
    ui.painter()
        .rect_filled(art, 10.0, Color32::from_black_alpha(74));
    let controls = Rect::from_center_size(art.center(), vec2(144.0, 52.0));
    let mut controls = ui.new_child(
        UiBuilder::new()
            .max_rect(controls)
            .layout(Layout::left_to_right(Align::Center)),
    );
    transport(app, &mut controls, now.as_ref(), &palette);

    let progress = Rect::from_min_max(
        pos2(art.left() + 10.0, art.bottom() - 51.0),
        pos2(art.right() - 10.0, art.bottom() - 6.0),
    );
    let mut progress_ui = ui.new_child(UiBuilder::new().max_rect(progress));
    timeline(app, &mut progress_ui, now.as_ref(), &palette);

    ui.add_space(5.0);
    let title = now.as_ref().map_or_else(
        || gettext(locale, "Nothing playing"),
        |track| track.title.as_str().into(),
    );
    for (label, size, color) in [
        (title.as_ref(), 19.0, palette.text),
        (
            now.as_ref().map_or("", |track| track.subtitle.as_str()),
            13.0,
            palette.secondary,
        ),
    ] {
        ui.add(
            egui::Label::new(
                egui::RichText::new(label)
                    .font(theme::semibold(size))
                    .color(color),
            )
            .truncate(),
        );
    }
    if now.as_ref().is_some_and(|track| track.playing) {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
        ui.ctx()
            .request_repaint_after_for(Duration::from_millis(200), parent);
    }
}

fn transport(app: &mut App, ui: &mut Ui, now: Option<&NowPlaying>, palette: &theme::Palette) {
    let playing = now.is_some_and(|track| track.playing);
    ui.spacing_mut().item_spacing.x = 9.0;
    ui.add_enabled_ui(now.is_some_and(|track| track.can_control), |ui| {
        let locale = app.locale;
        for (icon, label, size, action) in [
            (
                Icon::SkipBackFilled,
                gettext(locale, "Previous"),
                21.0,
                Action::Previous,
            ),
            (
                if playing {
                    Icon::PauseFilled
                } else {
                    Icon::PlayFilled
                },
                if playing {
                    gettext(locale, "Pause")
                } else {
                    gettext(locale, "Play")
                },
                28.0,
                Action::TogglePlay,
            ),
            (
                Icon::SkipForwardFilled,
                gettext(locale, "Next"),
                21.0,
                Action::Next,
            ),
        ] {
            if theme::icon_button(ui, icon, size, palette.text, palette.accent, &label).clicked() {
                app.actions.push(action);
            }
        }
    });
}

fn timeline(app: &mut App, ui: &mut Ui, now: Option<&NowPlaying>, palette: &theme::Palette) {
    let duration = now.map_or(0, |track| track.duration_ms);
    let mut position = now.map_or(0, |track| track.position_ms).min(duration);
    ui.spacing_mut().slider_width = ui.available_width();
    let response = ui.add_enabled(
        duration > 0 && now.is_some_and(|track| track.can_control),
        egui::Slider::new(&mut position, 0..=duration.max(1)).show_value(false),
    );
    if (response.changed() && !response.dragged()) || response.drag_stopped() {
        app.actions.push(Action::Seek(position));
    }
    egui::Sides::new().show(
        ui,
        |ui| {
            theme::text(
                ui,
                crate::util::format_duration_ms(position),
                theme::regular(11.0),
                palette.text,
            )
        },
        |ui| {
            theme::text(
                ui,
                crate::util::format_duration_ms(duration),
                theme::regular(11.0),
                palette.text,
            )
        },
    );
}
