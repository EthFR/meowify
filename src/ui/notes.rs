//! The notes library and its Markdown dialogs.
//!
//! Notes are the listener's own. They follow what GitHub renders in Markdown,
//! and a page can be about a song, an artist, an album, a playlist or a show,
//! which its page links back to.

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Rect, Sense, Stroke, Vec2,
    pos2, vec2,
};

use crate::app::App;
use crate::i18n::{Locale, gettext};
use crate::model::{Action, Dialog, Page};
use crate::notes::{self, Block, ListItem, Note};
use crate::theme::{self, Icon, Palette};

use super::widgets;

/// The width of the library's icon column, before a row's text.
const ROW_ICON: f32 = 46.0;
const ROW_HEIGHT: f32 = 62.0;

/// The library: every note, the newest first, with a way to start another.
pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        theme::icon(ui, Icon::NotebookPen, 26.0, palette.text);
        ui.add_space(6.0);
        theme::text(
            ui,
            gettext(locale, "Notes"),
            theme::bold(30.0),
            palette.text,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Plus),
                &gettext(locale, "New note"),
                false,
            )
            .clicked()
            {
                app.actions.push(Action::NewNote);
            }
        });
    });
    ui.add_space(2.0);
    theme::subtle(
        ui,
        &palette,
        &gettext(
            locale,
            "Markdown pages about songs, artists, and anything else.",
        ),
    );
    ui.add_space(16.0);

    if app.notes.is_empty() {
        widgets::empty_state(
            ui,
            &palette,
            Icon::NotebookPen,
            &gettext(locale, "No notes yet"),
            &gettext(
                locale,
                "Write down what you think of a song, an artist, or anything else. Formatting follows GitHub's Markdown.",
            ),
        );
        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            if theme::pill_button(ui, &palette, &gettext(locale, "New note"), true).clicked() {
                app.actions.push(Action::NewNote);
            }
        });
        return;
    }

    let filter_id = Id::new("notes-filter");
    let mut filter = ui
        .data(|data| data.get_temp::<String>(filter_id))
        .unwrap_or_default();
    widgets::search_field(
        ui,
        &palette,
        locale,
        Id::new("notes-filter-field"),
        &mut filter,
        &gettext(locale, "Search notes"),
        260.0,
    );
    ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
    let needle = filter.trim().to_lowercase();
    ui.add_space(12.0);

    // The rows read the pages by value: a click hands actions to the app while
    // its notes are borrowed.
    let rows: Vec<(String, String, String, String)> = app
        .notes
        .pages()
        .iter()
        .filter(|note| matches_note(note, &needle))
        .map(|note| {
            (
                note.id.clone(),
                note.title.clone(),
                note.subject_name.clone(),
                note.preview(),
            )
        })
        .collect();
    if rows.is_empty() {
        theme::subtle(ui, &palette, &gettext(locale, "No notes match the search."));
        return;
    }
    for (id, title, subject, preview) in rows {
        if note_row(ui, &palette, locale, &title, &subject, &preview).clicked() {
            app.actions.push(Action::Open(Page::Note(id)));
        }
    }
}

fn matches_note(note: &Note, needle: &str) -> bool {
    needle.is_empty()
        || note.title.to_lowercase().contains(needle)
        || note.subject_name.to_lowercase().contains(needle)
        || note.body.to_lowercase().contains(needle)
}

fn note_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: Locale,
    title: &str,
    subject: &str,
    preview: &str,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), title)
    });
    if ui.is_rect_visible(rect) {
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(theme::RADIUS),
                palette.surface_hover,
            );
        }
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 23.0, rect.center().y), Vec2::splat(20.0));
        Icon::NotebookPen
            .image(palette.secondary, 20.0)
            .paint_at(ui, icon_rect);
        let title = if title.trim().is_empty() {
            gettext(locale, "Untitled note")
        } else {
            title.to_string().into()
        };
        let text_left = rect.left() + ROW_ICON;
        let width = (rect.right() - 12.0 - text_left).max(40.0);
        // Drawn in a child of the row's rect, not through `Ui::put`: that one
        // centres its widget, which left the row's title in the middle of the
        // page instead of beside the note's icon.
        let title_rect = Rect::from_min_size(pos2(text_left, rect.top() + 10.0), vec2(width, 20.0));
        row_text(
            ui,
            title_rect,
            egui::RichText::new(title.as_ref())
                .font(theme::semibold(15.0))
                .color(palette.text),
        );
        let mut second = String::new();
        if !subject.is_empty() {
            second.push_str(subject);
            if !preview.is_empty() {
                second.push_str(" • ");
            }
        }
        second.push_str(preview);
        if !second.is_empty() {
            let second_rect =
                Rect::from_min_size(pos2(text_left, rect.top() + 32.0), vec2(width, 18.0));
            row_text(
                ui,
                second_rect,
                egui::RichText::new(second)
                    .font(theme::regular(13.0))
                    .color(palette.secondary),
            );
        }
    }
    theme::focus_ring(ui, &response);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One line of a library row, drawn in its own clipped child of `rect`.
/// `Ui::put` centres its widget in the rect, which left the row's text in the
/// middle of the page instead of beside the note's icon.
fn row_text(ui: &mut egui::Ui, rect: Rect, text: egui::RichText) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(child.clip_rect().intersect(rect));
    // Not selectable: the whole row is the button, so its text must not
    // claim clicks and drags for selecting text.
    child.add(egui::Label::new(text).truncate().selectable(false));
}

/// A note opens in Markdown preview. Creating a note starts in the editor.
pub(super) fn dialog(
    app: &mut App,
    ui: &mut egui::Ui,
    id: &str,
    editing: bool,
    confirm_delete: bool,
) {
    let palette = app.palette;
    let locale = app.locale;
    let Some(note) = app.notes.get(id).cloned() else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::NotebookPen,
            &gettext(locale, "This note is gone"),
            &gettext(locale, "It was deleted. The other notes are still here."),
        );
        if theme::pill_button(ui, &palette, &gettext(locale, "Close"), true).clicked() {
            app.actions.push(Action::CloseDialog);
        }
        return;
    };

    let mut title = note.title;
    let mut body = note.body;
    let untitled = gettext(locale, "Untitled note");
    if editing {
        Frame::new()
            .fill(palette.surface)
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(14, 4))
            .show(ui, |ui| {
                widgets::text_edit(
                    ui,
                    locale,
                    egui::TextEdit::singleline(&mut title)
                        .id(Id::new(("note-title", id)))
                        .hint_text(egui::RichText::new(untitled.as_ref()).color(palette.dim))
                        .font(theme::bold(22.0))
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY),
                );
            });
    } else {
        let label = if title.trim().is_empty() {
            untitled.as_ref()
        } else {
            &title
        };
        theme::text(ui, label, theme::bold(22.0), palette.text);
    }

    if let Some(uri) = &note.subject {
        show_subject(app, ui, uri, &note.subject_name);
    }
    ui.add_space(10.0);

    let height = (ui.ctx().content_rect().height() * 0.48).max(100.0);
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt(("note-content", id, editing))
                .max_height(height)
                .show(ui, |ui| {
                    if editing {
                        let hint = gettext(locale, "Write with GitHub's Markdown. **bold**, *italic*, # headings, - lists, > quotes, `code`.");
                        widgets::text_edit(
                            ui, locale,
                            egui::TextEdit::multiline(&mut body)
                                .id(Id::new(("note-body", id)))
                                .hint_text(egui::RichText::new(hint.as_ref()).color(palette.dim))
                                .font(FontId::monospace(14.0))
                                .frame(Frame::NONE)
                                .desired_rows(10)
                                .desired_width(f32::INFINITY),
                        );
                    } else if body.trim().is_empty() {
                        theme::subtle(ui, &palette, &gettext(locale, "Nothing to preview yet."));
                    } else {
                        markdown(app, ui, &body);
                    }
                });
        });

    if editing {
        app.notes
            .update(id, title, body, jiff::Timestamp::now().as_second());
    }

    ui.add_space(14.0);
    let change = |editing, confirm_delete| {
        Action::ShowDialog(Dialog::Note {
            id: id.to_owned(),
            editing,
            confirm_delete,
        })
    };
    if confirm_delete {
        theme::text(
            ui,
            gettext(locale, "Delete this note? It cannot be brought back."),
            theme::medium(13.5),
            palette.text,
        );
        ui.add_space(8.0);
    }
    // Leave the actions in view even when a long note is scrolled.
    ui.horizontal_wrapped(|ui| {
        if confirm_delete {
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(change(editing, false));
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Delete"), true).clicked() {
                app.actions.push(Action::DeleteNote(id.to_owned()));
            }
        } else {
            let (icon, label) = if editing {
                (Icon::Eye, gettext(locale, "Preview"))
            } else {
                (Icon::Pencil, gettext(locale, "Edit"))
            };
            if theme::soft_button(ui, &palette, Some(icon), &label, false).clicked() {
                app.actions.push(change(!editing, false));
            }
            if theme::icon_button(
                ui,
                Icon::Trash,
                18.0,
                palette.secondary,
                palette.danger,
                &gettext(locale, "Delete note"),
            )
            .clicked()
            {
                app.actions.push(change(editing, true));
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Done"), true).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        }
    });
}

fn show_subject(app: &mut App, ui: &mut egui::Ui, uri: &str, name: &str) {
    let palette = app.palette;
    let label = if name.trim().is_empty() {
        gettext(app.locale, "Open what this note is about")
    } else {
        std::borrow::Cow::Borrowed(name)
    };
    ui.add_space(6.0);
    if let Some(target) = subject_page(uri) {
        if theme::soft_button(ui, &palette, Some(subject_icon(uri)), &label, false).clicked() {
            app.actions.push(Action::CloseDialog);
            app.actions.push(Action::Open(target));
        }
    } else if uri.starts_with("spotify:audiobook:")
        && let Some(url) = crate::util::open_spotify_url(uri)
    {
        if theme::soft_button(ui, &palette, Some(Icon::ExternalLink), &label, false).clicked() {
            app.actions.push(Action::OpenUrl(url));
        }
    } else if !name.trim().is_empty() {
        ui.horizontal(|ui| {
            theme::icon(ui, subject_icon(uri), 15.0, palette.secondary);
            theme::text(ui, label, theme::medium(13.0), palette.secondary);
        });
    }
}

/// The page a note's subject opens, when it has one here.
fn subject_page(uri: &str) -> Option<Page> {
    if let Some(id) = uri.strip_prefix("spotify:track:") {
        return Some(Page::Song(id.to_string()));
    }
    Page::from_uri(uri)
}

/// Draws a page's Markdown the way GitHub does.
fn markdown(app: &mut App, ui: &mut egui::Ui, source: &str) {
    let palette = app.palette;
    for block in notes::blocks(source) {
        match block {
            Block::Heading { level, text } => {
                let size = match level {
                    1 => 26.0,
                    2 => 21.0,
                    3 => 18.0,
                    4 => 16.0,
                    _ => 14.5,
                };
                ui.add_space(if level <= 2 { 10.0 } else { 6.0 });
                inline(app, ui, &text, size, palette.text, true);
                ui.add_space(3.0);
            }
            Block::Paragraph(text) => {
                inline(app, ui, &text, 14.5, palette.text, false);
                ui.add_space(4.0);
            }
            Block::Bullets(items) => {
                list(app, ui, &items, None);
                ui.add_space(4.0);
            }
            Block::Numbered(items) => {
                list(app, ui, &items, Some(1));
                ui.add_space(4.0);
            }
            Block::Quote(text) => {
                Frame::new()
                    .fill(palette.panel)
                    .corner_radius(CornerRadius::same(theme::RADIUS_SMALL))
                    .inner_margin(Margin {
                        left: 12,
                        right: 10,
                        top: 8,
                        bottom: 8,
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        inline(app, ui, &text, 14.0, palette.secondary, false);
                    });
                ui.add_space(4.0);
            }
            Block::Code { language, text } => {
                code_block(ui, &palette, &language, &text);
                ui.add_space(6.0);
            }
            Block::Rule => {
                ui.add_space(6.0);
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().hline(
                    rect.x_range(),
                    rect.center().y,
                    Stroke::new(1.0, palette.outline),
                );
                ui.add_space(6.0);
            }
        }
    }
}

fn code_block(ui: &mut egui::Ui, palette: &Palette, language: &str, text: &str) {
    Frame::new()
        .fill(palette.panel)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(theme::RADIUS_SMALL))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if !language.is_empty() {
                theme::text(ui, language.to_string(), theme::regular(11.5), palette.dim);
            }
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(FontId::monospace(13.0))
                        .color(palette.text),
                )
                .wrap(),
            );
        });
}

/// A bullet, numbered or task list, nested by its indentation.
fn list(app: &mut App, ui: &mut egui::Ui, items: &[ListItem], numbered: Option<u32>) {
    let palette = app.palette;
    for (index, item) in items.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.add_space(f32::from(item.depth) * 18.0);
            match item.task {
                Some(done) => task_box(ui, &palette, done),
                None => {
                    let marker = match numbered {
                        Some(first) => format!("{}.", first + index as u32),
                        None => "•".to_string(),
                    };
                    theme::text(ui, marker, theme::regular(14.0), palette.secondary);
                }
            }
            ui.add_space(6.0);
            inline(app, ui, &item.text, 14.5, palette.text, false);
        });
    }
}

fn task_box(ui: &mut egui::Ui, palette: &Palette, done: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    let rect = Rect::from_center_size(rect.center(), Vec2::splat(13.0));
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(3),
        if done { palette.accent } else { palette.panel },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(
            1.0,
            if done {
                palette.accent
            } else {
                palette.outline
            },
        ),
        egui::StrokeKind::Inside,
    );
    if done {
        theme::paint_icon(ui, Icon::Check, rect, 10.0, palette.on_accent);
    }
}

/// One line of inline Markdown: bold, italics, strike-through, code and links.
fn inline(app: &mut App, ui: &mut egui::Ui, text: &str, size: f32, color: Color32, bold: bool) {
    let palette = app.palette;
    let spans = notes::spans(text);
    if spans.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans {
            if span.text.is_empty() {
                continue;
            }
            let font = if bold || span.bold {
                theme::bold(size)
            } else if span.italic {
                theme::semibold(size)
            } else {
                theme::regular(size)
            };
            let mut rich = egui::RichText::new(&span.text).font(font).color(color);
            if span.italic {
                rich = rich.italics();
            }
            if span.strike {
                rich = rich.strikethrough();
            }
            if span.code {
                rich = rich
                    .monospace()
                    .background_color(palette.surface_hover)
                    .color(palette.text);
            }
            match &span.link {
                Some(target) => {
                    let response = ui
                        .add(
                            egui::Label::new(rich.color(palette.accent).underline())
                                .sense(Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        follow(app, target);
                    }
                }
                None => {
                    ui.add(egui::Label::new(rich).wrap());
                }
            }
        }
    });
}

/// Follows a link in a page: a Spotify link opens its page here, and a web
/// address opens in the browser.
fn follow(app: &mut App, target: &str) {
    if target.starts_with("spotify:") {
        if let Some(page) = subject_page(target) {
            app.actions.push(Action::CloseDialog);
            app.actions.push(Action::Open(page));
        }
        return;
    }
    if target.starts_with("http://")
        || target.starts_with("https://")
        || target.starts_with("mailto:")
    {
        app.actions.push(Action::OpenUrl(target.to_string()));
    }
}

/// The icon a page about `uri` wears in menus.
pub fn subject_icon(uri: &str) -> Icon {
    match uri.split(':').nth(1) {
        Some("track") => Icon::Music,
        Some("artist") => Icon::User,
        Some("album") => Icon::Disc,
        Some("playlist") => Icon::ListMusic,
        Some("show") => Icon::Mic,
        Some("audiobook") => Icon::Bookmark,
        _ => Icon::NotebookPen,
    }
}
