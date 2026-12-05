use std::time::Duration;

use egui::{
    Align, Color32, Frame, Layout, Margin, Rect, Sense, Stroke, Ui, UiBuilder, ViewportBuilder,
    ViewportClass, ViewportCommand, ViewportId, WindowLevel, pos2, vec2,
};

use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::model::{Action, Dialog};
use crate::theme::{self, Icon};

use super::widgets::{self, SliderEvent, thin_slider};

const MIN_WIDTH: f32 = 280.0;
const MIN_HEIGHT: f32 = 360.0;
const QUEUE_WIDTH: f32 = 224.0;
const LYRICS_WIDTH: f32 = 240.0;
const PANEL_WIDTH_ID: &str = "mini-player-panel-width";

pub(crate) fn reset_panel_size(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<f32>(egui::Id::new(PANEL_WIDTH_ID)));
}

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
            .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT])
            .with_decorations(false)
            .with_resizable(true)
            .with_transparent(app.glass_backdrop_active)
            .with_taskbar(false)
            .with_window_level(WindowLevel::AlwaysOnTop),
        |ui, class| {
            if class == ViewportClass::EmbeddedWindow {
                layout(app, ui, parent, false);
            } else {
                if ui.input(|input| input.viewport().close_requested()) {
                    app.actions.push(Action::ToggleMiniPlayer);
                    return;
                }
                resize_grip(ui, &app.palette);
                egui::CentralPanel::default()
                    .frame(
                        Frame::new()
                            .fill(app.palette.window)
                            .stroke(Stroke::new(1.0, app.palette.outline))
                            .inner_margin(Margin::same(11)),
                    )
                    .show(ui, |ui| layout(app, ui, parent, true));
            }
        },
    );
}

fn resize_grip(ui: &mut Ui, palette: &theme::Palette) {
    let corner = ui.max_rect().right_bottom() - vec2(3.0, 3.0);
    let grip = ui.interact(
        Rect::from_min_max(corner - vec2(12.0, 12.0), corner + vec2(3.0, 3.0)),
        ui.make_persistent_id("resize-mini-player"),
        Sense::drag(),
    );
    if grip.hovered() || grip.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
    }
    if grip.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(
            egui::ResizeDirection::SouthEast,
        ));
    }
    let painter = ui
        .ctx()
        .layer_painter(egui::LayerId::new(egui::Order::Foreground, grip.id));
    for offset in [4.0, 8.0] {
        painter.line_segment(
            [corner - vec2(offset, 0.0), corner - vec2(0.0, offset)],
            Stroke::new(1.0, palette.secondary),
        );
    }
}

fn layout(app: &mut App, ui: &mut Ui, parent: ViewportId, native: bool) {
    let panel_width = if app.show_mini_queue {
        QUEUE_WIDTH
    } else {
        0.0
    } + if app.show_mini_lyrics {
        LYRICS_WIDTH
    } else {
        0.0
    };
    if native {
        let id = egui::Id::new(PANEL_WIDTH_ID);
        let previous = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0);
        if previous != panel_width {
            let size = ui.ctx().content_rect().size();
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(
                    MIN_WIDTH + panel_width,
                    MIN_HEIGHT,
                )));
            ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                (size.x - previous).max(MIN_WIDTH) + panel_width,
                size.y,
            )));
            ui.data_mut(|data| data.insert_temp(id, panel_width));
        }
    } else if panel_width > 0.0 {
        // An embedded egui window has no native geometry to resize.
        let viewport = ui.ctx().content_rect();
        ui.set_width((312.0 + panel_width).min((viewport.width() - 24.0).max(1.0)));
        ui.set_height(408.0_f32.min((viewport.height() - 48.0).max(1.0)));
    }

    let action_start = app.actions.len();
    let panels_opacity = crate::motion::change_opacity(
        ui.ctx(),
        ui.make_persistent_id("mini-side-panels"),
        egui::Id::new((app.show_mini_queue, app.show_mini_lyrics)),
    );
    if ui.available_width() >= MIN_WIDTH - 26.0 + panel_width {
        let panel_frame = Frame::new().inner_margin(Margin::same(9));
        if app.show_mini_lyrics {
            egui::Panel::right("mini-player-lyrics")
                .resizable(false)
                .exact_size(LYRICS_WIDTH)
                .show_separator_line(false)
                .frame(panel_frame)
                .show(ui, |ui| {
                    ui.multiply_opacity(panels_opacity);
                    panel_header(app, ui, "Lyrics", Action::ToggleMiniLyrics);
                    let now = app.now_playing();
                    super::lyrics::synced_card_contents(
                        app,
                        ui,
                        now.as_ref(),
                        ui.available_height(),
                        theme::semibold(18.0),
                    );
                });
        }
        if app.show_mini_queue {
            egui::Panel::right("mini-player-queue")
                .resizable(false)
                .exact_size(QUEUE_WIDTH)
                .show_separator_line(false)
                .frame(panel_frame)
                .show(ui, |ui| {
                    ui.multiply_opacity(panels_opacity);
                    panel_header(app, ui, "Queue", Action::ToggleMiniQueue);
                    super::queue::compact_contents(app, ui);
                });
        }
    }
    contents(app, ui, parent, native);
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
    super::dialogs::show_mini_queue_picker(app, ui.ctx());
}

fn panel_header(app: &mut App, ui: &mut Ui, label: &'static str, close: Action) {
    let palette = app.palette;
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            theme::text(
                ui,
                gettext(app.locale, label),
                theme::semibold(14.0),
                palette.text,
            )
        },
        |ui| {
            if matches!(close, Action::ToggleMiniQueue)
                && super::queue::add_songs_button(ui, &palette, app.locale)
            {
                app.actions.push(Action::ShowQueueSongPicker { mini: true });
            }
            if theme::icon_button(
                ui,
                Icon::X,
                14.0,
                palette.secondary,
                palette.text,
                &gettext(app.locale, "Close"),
            )
            .clicked()
            {
                app.actions.push(close);
            }
        },
    );
    ui.add_space(6.0);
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
        (ui.available_height() - 49.0).max(140.0)
    } else {
        260.0
    };
    let (art, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let cover = Rect::from_center_size(art.center(), egui::Vec2::splat(art.width().min(height)));
    let artwork = now
        .as_ref()
        .and_then(|track| track.art_url.as_deref().or(track.art_small.as_deref()));
    widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "mini-player",
        artwork,
        cover,
        8.0,
    );
    if let Some(now) = now.as_ref() {
        artwork_controls(app, ui, now, artwork, cover);
    }
    ui.add_space(3.0);
    track_footer(app, ui, now.as_ref());
    if now.as_ref().is_some_and(|track| track.playing) {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
        ui.ctx()
            .request_repaint_after_for(Duration::from_millis(200), parent);
    }
}

fn artwork_controls(
    app: &mut App,
    ui: &mut Ui,
    now: &NowPlaying,
    artwork: Option<&str>,
    cover: Rect,
) {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id("artwork-controls");
    let hovered = ui.rect_contains_pointer(cover);
    let focused_control = ctx
        .memory(|memory| memory.focused())
        .and_then(|focused| ctx.read_response(focused))
        .is_some_and(|response| {
            response.has_focus()
                && response.layer_id == ui.layer_id()
                && cover.contains_rect(response.rect)
        });
    let seek_id = id.with("seek");
    let revealed = hovered || focused_control || ctx.is_being_dragged(seek_id);
    let opacity = ctx.animate_bool_with_time(id, revealed, crate::motion::seconds(&ctx, 0.16));
    let mut overlay = ui.new_child(UiBuilder::new().id_salt(id).max_rect(cover));
    overlay.multiply_opacity(opacity);
    if opacity > 0.0 {
        if let Some(texture) =
            artwork.and_then(|url| app.softened_covers.texture(&ctx, app.backend.art(), url))
        {
            widgets::paint_cover_texture(
                &overlay,
                (&texture).into(),
                cover,
                egui::CornerRadius::same(8),
                false,
            );
        }
        overlay
            .painter()
            .rect_filled(cover, 8.0, Color32::from_black_alpha(124));
    }
    // The controls stay in the keyboard order even when their paint has faded out.
    let palette = theme::Palette {
        dark: true,
        window: Color32::from_gray(23),
        text: Color32::WHITE,
        secondary: Color32::from_gray(218),
        surface_hover: Color32::from_gray(105),
        ..app.palette
    };
    if !now.can_control {
        overlay.disable();
    }
    super::player_bar::transport_controls(app, &mut overlay, Some(now), &palette, cover.center());
    let progress = Rect::from_min_max(
        pos2(cover.left() + 9.0, cover.bottom() - 24.0),
        pos2(cover.right() - 9.0, cover.bottom() - 8.0),
    );
    let mut progress_ui = overlay.new_child(UiBuilder::new().max_rect(progress));
    timeline(app, &mut progress_ui, now, &palette, seek_id);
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
    let lyrics = gettext(locale, "Lyrics");
    let button_gap = 4.0;
    let text_width =
        ui.available_width() - 4.0 * (button_size + theme::ICON_BUTTON_PAD + button_gap);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = button_gap;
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
        let queue = gettext(locale, "Queue");
        let response = theme::icon_button(
            ui,
            Icon::ListEnd,
            button_size,
            if app.show_mini_queue {
                palette.accent
            } else {
                palette.secondary
            },
            palette.text,
            &queue,
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Checkbox,
                true,
                app.show_mini_queue,
                &queue,
            )
        });
        if response.clicked() {
            app.actions.push(Action::ToggleMiniQueue);
        }
        let response = ui
            .add_enabled_ui(now.is_some_and(|track| !track.is_episode), |ui| {
                theme::icon_button(
                    ui,
                    Icon::Mic,
                    button_size,
                    if app.show_mini_lyrics {
                        palette.accent
                    } else {
                        palette.secondary
                    },
                    palette.text,
                    &lyrics,
                )
            })
            .inner;
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Checkbox,
                response.enabled(),
                app.show_mini_lyrics,
                &lyrics,
            )
        });
        if response.clicked() {
            app.actions.push(Action::ToggleMiniLyrics);
        }
        ui.push_id(item.as_ref().map(|item| item.uri()), |ui| {
            let can_add = app.network_reachable
                && app.user_id().is_some()
                && item.as_ref().is_some_and(widgets::playlist_track);
            ui.add_enabled_ui(item.is_some(), |ui| {
                let add = ui
                    .add_enabled_ui(can_add, |ui| {
                        theme::icon_button(
                            ui,
                            Icon::ListPlus,
                            button_size,
                            palette.secondary,
                            palette.text,
                            &gettext(locale, "Add to playlist"),
                        )
                    })
                    .inner;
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
                    let picker = can_add
                        .then(|| {
                            egui::Popup::menu(&add)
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
                                })
                        })
                        .flatten();
                    if picker.is_none() {
                        if !can_add {
                            egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&add));
                        }
                        ui.data_mut(|data| data.remove::<(u64, String)>(query_id));
                    }
                    egui::Popup::menu(&more)
                        .align(egui::RectAlign::TOP_END)
                        .frame(widgets::menu_frame(&palette))
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            let context = app.editable_context_playlist();
                            widgets::item_menu(ui, app, item, context.as_ref(), None);
                        });
                }
            });
        });
    });
}

fn timeline(app: &mut App, ui: &mut Ui, now: &NowPlaying, palette: &theme::Palette, id: egui::Id) {
    let duration = now.duration_ms;
    let position = now.position_ms.min(duration);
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
        theme::text(ui, elapsed, font.clone(), palette.secondary);
        ui.add_enabled_ui(duration > 0, |ui| {
            match thin_slider(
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
            }
        });
        theme::text(ui, total, font, palette.secondary);
    });
}
