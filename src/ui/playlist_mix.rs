//! Docked controls for the current playlist's local transition effects.

use egui::{Align, CornerRadius, Frame, Layout, Margin, Stroke};

use crate::app::{App, Target};
use crate::i18n::{Locale, gettext};
use crate::mix::{Effect, Eq, Filter, Loop, Preset, Settings};
use crate::model::{Action, Page};
use crate::theme::{self, Icon};

pub(super) fn visible(app: &App) -> bool {
    matches!((app.page(), &app.mix_panel), (Page::Playlist(id), Some(draft)) if id == &draft.id)
}

pub(super) fn show(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let smart_available = app.smart_shuffle_available();
    let mut smart = app.smart_shuffle_active();
    let local = app.target() == Target::Local;
    let visible = visible(app);
    let mut expanded = visible;
    let draft_id = egui::Id::new("playlist-mix-closing-draft");
    let mut closing = ui.data(|data| data.get_temp::<crate::mix::Draft>(draft_id));
    let draft = if visible {
        app.mix_panel.as_mut()
    } else {
        closing.as_mut()
    };
    let width_id = egui::Id::new("playlist-mix-width");
    let width = ui
        .data(|data| data.get_temp::<f32>(width_id))
        .unwrap_or(348.0);
    let fit = super::yielding_panel(
        ui.ctx(),
        "playlist-mix-panel",
        260.0..=480.0,
        width,
        ui.available_width() - super::topbar::least_width(ui.ctx()),
    );
    let panel = egui::Panel::right("playlist-mix-panel")
        .resizable(true)
        .drag_to_open(false)
        .default_size(width)
        .size_range(fit.range.clone())
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::same(14)),
        )
        .show_collapsible(ui, &mut expanded, |ui| {
            let Some(draft) = draft else { return };
            if !visible {
                ui.disable();
            }
            let reserved =
                super::window_controls_reservation(ui.ctx(), false, true, ui.available_width());
            ui.add_space(reserved.lyrics_top);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(
                    ui,
                    Icon::X,
                    16.0,
                    palette.secondary,
                    palette.text,
                    &gettext(locale, "Close Mix"),
                )
                .clicked()
                {
                    app.actions.push(Action::ClosePlaylistMix);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    theme::icon(ui, Icon::AudioLines, 19.0, palette.accent);
                    theme::text(
                        ui,
                        gettext(locale, "Playlist Mix"),
                        theme::bold(19.0),
                        palette.text,
                    );
                });
            });
            theme::text(
                ui,
                draft.name.as_str(),
                theme::regular(14.0),
                palette.secondary,
            );
            ui.add_space(12.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    mix_preview(ui, &palette, draft.settings.volume, locale);
                    ui.add_space(12.0);
                    theme::text(
                        ui,
                        gettext(locale, "Presets"),
                        theme::semibold(13.0),
                        palette.secondary,
                    );
                    ui.horizontal_wrapped(|ui| {
                        let presets = [
                            (gettext(locale, "Off"), Settings::default()),
                            (
                                gettext(locale, "Auto"),
                                Settings {
                                    volume: Preset::Auto,
                                    ..Settings::default()
                                },
                            ),
                            (
                                gettext(locale, "Fade"),
                                Settings {
                                    volume: Preset::Fade,
                                    ..Settings::default()
                                },
                            ),
                            (
                                gettext(locale, "Rise"),
                                Settings {
                                    volume: Preset::FadeIn,
                                    filter: Filter::HighPass,
                                    ..Settings::default()
                                },
                            ),
                            (
                                gettext(locale, "Blend"),
                                Settings {
                                    volume: Preset::Fade,
                                    eq: Eq::BassSwap,
                                    ..Settings::default()
                                },
                            ),
                            (
                                gettext(locale, "Wave"),
                                Settings {
                                    volume: Preset::Auto,
                                    effects: Effect::Pulse,
                                    ..Settings::default()
                                },
                            ),
                            (
                                gettext(locale, "Melt"),
                                Settings {
                                    volume: Preset::Fade,
                                    filter: Filter::LowPass,
                                    effects: Effect::Echo,
                                    ..Settings::default()
                                },
                            ),
                        ];
                        for (label, settings) in presets {
                            if theme::soft_button(
                                ui,
                                &palette,
                                None,
                                &label,
                                settings == draft.settings,
                            )
                            .clicked()
                            {
                                draft.settings = settings;
                            }
                        }
                    });
                    ui.add_space(12.0);
                    option(
                        ui,
                        &palette,
                        &gettext(locale, "Volume"),
                        &mut draft.settings.volume,
                        &Preset::ALL,
                        |v| v.label(locale),
                    );
                    option(
                        ui,
                        &palette,
                        &gettext(locale, "EQ"),
                        &mut draft.settings.eq,
                        Eq::ALL,
                        |v| v.label(locale),
                    );
                    option(
                        ui,
                        &palette,
                        &gettext(locale, "Filter"),
                        &mut draft.settings.filter,
                        Filter::ALL,
                        |v| v.label(locale),
                    );
                    option(
                        ui,
                        &palette,
                        &gettext(locale, "Effects"),
                        &mut draft.settings.effects,
                        Effect::ALL,
                        |v| v.label(locale),
                    );
                    option(
                        ui,
                        &palette,
                        &gettext(locale, "Looping"),
                        &mut draft.settings.looping,
                        Loop::ALL,
                        |v| v.label(locale),
                    );
                    if !local {
                        ui.label(gettext(
                            locale,
                            "Transition settings apply on the built-in player.",
                        ));
                    }
                    ui.add_space(12.0);
                    ui.add_enabled_ui(smart_available, |ui| {
                        ui.horizontal(|ui| {
                            let label = gettext(locale, "Smart Shuffle");
                            if super::widgets::switch(ui, &palette, &label, &mut smart).changed() {
                                app.actions.push(Action::ToggleSmartShuffle);
                            }
                            theme::text(ui, label, theme::medium(14.0), palette.text);
                        });
                    });
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Save"), true)
                            .clicked()
                        {
                            app.actions.push(Action::SetPlaylistMix {
                                id: draft.id.clone(),
                                settings: draft.settings,
                            });
                            app.actions.push(Action::ClosePlaylistMix);
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false)
                            .clicked()
                        {
                            app.actions.push(Action::ClosePlaylistMix);
                        }
                    });
                });
        });
    if visible {
        if let Some(draft) = &app.mix_panel {
            ui.data_mut(|data| data.insert_temp(draft_id, draft.clone()));
        }
        if !expanded {
            app.actions.push(Action::ClosePlaylistMix);
        }
    } else if panel.is_none() {
        ui.data_mut(|data| data.remove::<crate::mix::Draft>(draft_id));
    }
    let Some(panel) = panel else { return };
    let measured = panel.response.rect.width();
    if (width - measured).abs() > 1.0
        && visible
        && super::panel_dragged(ui.ctx(), "playlist-mix-panel")
    {
        ui.data_mut(|data| data.insert_temp(width_id, measured));
    }
}

fn option<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    title: &str,
    selected: &mut T,
    choices: &[T],
    label: impl Fn(T) -> std::borrow::Cow<'static, str>,
) {
    Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                theme::text(ui, title, theme::semibold(13.0), palette.text);
                egui::ComboBox::from_id_salt(title)
                    .selected_text(label(*selected))
                    .show_ui(ui, |ui| {
                        for &choice in choices {
                            ui.selectable_value(selected, choice, label(choice));
                        }
                    });
            });
        });
    ui.add_space(5.0);
}

fn mix_preview(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    preset: crate::mix::Preset,
    locale: Locale,
) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 116.0),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), palette.surface);
    let plot = egui::Rect::from_min_max(
        rect.min + egui::vec2(12.0, 30.0),
        rect.max - egui::vec2(12.0, 12.0),
    );
    let center = plot.center().x;
    let half = plot.width() / 2.0;
    painter.hline(
        plot.x_range(),
        plot.bottom(),
        Stroke::new(1.0, palette.outline),
    );
    painter.vline(center, plot.y_range(), Stroke::new(1.0, palette.outline));
    let mut outgoing = Vec::with_capacity(33);
    let mut incoming = Vec::with_capacity(33);
    for index in 0..=32 {
        let part = index as f32 / 32.0;
        let (out, next) = preset.preview(3000 * index / 32);
        outgoing.push(egui::pos2(
            center - part * half,
            plot.bottom() - out * plot.height(),
        ));
        incoming.push(egui::pos2(
            center + part * half,
            plot.bottom() - next * plot.height(),
        ));
    }
    painter.add(egui::Shape::line(
        outgoing,
        Stroke::new(2.5, palette.secondary),
    ));
    painter.add(egui::Shape::line(
        incoming,
        Stroke::new(2.5, palette.accent),
    ));
    let label_y = rect.top() + 14.0;
    for (x, align, label, color) in [
        (
            plot.left(),
            egui::Align2::LEFT_CENTER,
            gettext(locale, "Outgoing song"),
            palette.secondary,
        ),
        (
            plot.right(),
            egui::Align2::RIGHT_CENTER,
            gettext(locale, "Incoming song"),
            palette.accent,
        ),
    ] {
        painter.text(
            egui::pos2(x, label_y),
            align,
            label,
            theme::medium(12.0),
            color,
        );
    }
}
