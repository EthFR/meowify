//! Modal dialogs: playlist details, confirmations, shortcuts.

use egui::{Align, CornerRadius, Frame, Layout, Margin, Stroke};

use crate::api::models::{PlayableItem, PlaylistItem, Track};
use crate::app::App;
use crate::i18n::{Locale, gettext, ngettext};
use crate::model::{Action, Dialog, Loadable, Page, QueueSongSource};
use crate::theme;

pub fn show(app: &mut App, ctx: &egui::Context) {
    if !mini_queue_picker_open(app) {
        show_in_viewport(app, ctx, egui::Id::new("dialog"));
    }
}

pub(super) fn show_mini_queue_picker(app: &mut App, ctx: &egui::Context) {
    if mini_queue_picker_open(app) {
        show_in_viewport(app, ctx, egui::Id::new("mini-queue-dialog"));
    }
}

fn mini_queue_picker_open(app: &App) -> bool {
    app.mini_queue_picker && matches!(app.dialog, Some(Dialog::AddQueueSongs { .. }))
}

fn show_in_viewport(app: &mut App, ctx: &egui::Context, id: egui::Id) {
    let Some(dialog) = app.dialog.clone() else {
        return;
    };
    if let Dialog::CoverArt { url, shown, title } = &dialog {
        cover_art(app, ctx, url, shown.as_deref(), title);
        return;
    }
    let palette = app.palette;
    let locale = app.locale;
    let frame = Frame::new()
        .fill(palette.overlay)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(theme::RADIUS + 4))
        .inner_margin(Margin::same(24))
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 40,
            spread: 0,
            color: palette.shadow,
        });
    let response = egui::Modal::new(id)
        .area(egui::Modal::default_area(id).fade_in(!crate::motion::reduced(ctx)))
        .frame(frame)
        .backdrop_color(egui::Color32::from_black_alpha(if palette.dark {
            150
        } else {
            80
        }))
        .show(ctx, |ui| {
            let width = if matches!(dialog, Dialog::Note { .. }) {
                (ctx.content_rect().width() - 80.0).clamp(240.0, 650.0)
            } else if matches!(dialog, Dialog::AddQueueSongs { .. }) {
                (ctx.content_rect().width() - 80.0).clamp(230.0, 600.0)
            } else {
                420.0
            };
            ui.set_width(width);
            match dialog {
                Dialog::SongCredits(track) => {
                    theme::text(ui, gettext(locale, "Credits"), theme::bold(22.0), palette.text);
                    theme::text(ui, &track.name, theme::semibold(16.0), palette.text);
                    ui.add_space(8.0);
                    if !track.artists.is_empty() {
                        theme::subtle(ui, &palette, &gettext(locale, "Performed by"));
                        theme::text(ui, track.artist_names(), theme::regular(14.0), palette.text);
                    }
                    if let Some(album) = &track.album {
                        for notice in &album.copyrights {
                            theme::subtle(ui, &palette, &notice.text);
                        }
                    }
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        if theme::soft_button(ui, &palette, None, &gettext(locale, "Full credits in Spotify"), false).clicked() {
                            app.actions.push(Action::OpenInSpotify(track.uri.clone()));
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Done"), true).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::Note { id, editing, confirm_delete } => {
                    super::notes::dialog(app, ui, &id, editing, confirm_delete);
                }
                // Drawn by cover_art above.
                Dialog::CoverArt { .. } => {}
                Dialog::PersonalAppIntro => {
                    theme::text(ui, gettext(locale, "Register Spotifast with Spotify"), theme::bold(20.0), palette.text);
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(egui::RichText::new(gettext(locale, "You're on the shared sign-in Spotifast used before. Spotifast no longer offers it, and Spotify can stop accepting it at any time. Register Spotifast so nothing stops your music. It takes about two minutes.")).font(theme::regular(14.0)).color(palette.secondary)).wrap());
                    ui.add_space(10.0);
                    ui.add_space(8.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Register Spotifast"), true).clicked() {
                            app.actions.push(Action::OpenPersonalAppSetup);
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Not now"), false).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::CreatePlaylist { .. } => create_playlist(app, ui),
                Dialog::CreateAiPlaylist { .. } => create_ai_playlist(app, ui),
                Dialog::CreateMixedPlaylist { .. } | Dialog::CreateLibraryFolder { .. } => create_named_item(app, ui),
                Dialog::BlendPlaylists { .. } => blend_playlists(app, ui),
                Dialog::JamUnavailable => {
                    theme::text(ui, gettext(locale, "Spotify Jam"), theme::bold(20.0), palette.text);
                    ui.label(gettext(locale, "Spotify’s public API does not let Spotifast host or join Jams."));
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Close"), false).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::AddPlaylistSongs { .. } => add_playlist_songs(app, ui),
                Dialog::AddQueueSongs { .. } => add_queue_songs(app, ui),
                Dialog::EditPlaylist { .. } => edit_playlist(app, ui),
                Dialog::ConfirmDeletePlaylist { id, name, owned } => {
                    theme::text(
                        ui,
                        if owned {
                            gettext(locale, "Delete playlist?")
                        } else {
                            gettext(locale, "Remove from Your Library?")
                        },
                        theme::bold(20.0),
                        palette.text,
                    );
                    ui.add_space(8.0);
                    let body = if owned {
                        // Translators: {name} is a playlist name.
                        gettext(locale, "Delete “{name}”? You can recover it from Spotify for 90 days.")
                    } else {
                        // Translators: {name} is a playlist name.
                        gettext(locale, "“{name}” will no longer appear in Your Library.")
                    }
                    .replace("{name}", &name);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(body)
                                .font(theme::regular(14.0))
                                .color(palette.secondary),
                        )
                        .wrap(),
                    );
                    ui.add_space(20.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(
                            ui,
                            &palette,
                            &if owned {
                                gettext(locale, "Delete")
                            } else {
                                gettext(locale, "Remove")
                            },
                            true,
                        )
                        .clicked()
                        {
                            app.actions.push(Action::DeletePlaylist(id.clone()));
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::ConfirmPlaylistDuplicates {
                    playlist_id,
                    playlist_name,
                    items,
                    position,
                    duplicate_uris,
                } => {
                    let multiple = items.len() > 1;
                    theme::text(
                        ui,
                        if multiple {
                            gettext(locale, "Songs already in this playlist")
                        } else {
                            gettext(locale, "Song already in this playlist")
                        },
                        theme::bold(20.0),
                        palette.text,
                    );
                    ui.add_space(8.0);
                    let body = duplicate_message(locale, &playlist_name, &items, &duplicate_uris);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(body)
                                .font(theme::regular(14.0))
                                .color(palette.secondary),
                        )
                        .wrap(),
                    );
                    ui.add_space(20.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Add anyway"), true).clicked() {
                            app.actions.push(Action::ConfirmAddToPlaylist {
                                playlist_id: playlist_id.clone(),
                                playlist_name: playlist_name.clone(),
                                items: items.clone(),
                                position,
                            });
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::Shortcuts => {
                    theme::text(ui, gettext(locale, "Keyboard shortcuts"), theme::bold(20.0), palette.text);
                    ui.add_space(12.0);
                    // `theme::text` truncates, which in a grid makes each cell
                    // claim almost no width and turns "Ctrl+Shift+A" into
                    // "Ctrl…". A shortcut is unusable when abbreviated, so
                    // these cells are sized to their content.
                    let cell = |ui: &mut egui::Ui, text: &str, font: egui::FontId, color| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(text).font(font).color(color))
                                .extend()
                                .selectable(false),
                        );
                    };
                    // The list is longer than a small screen is tall, so it
                    // scrolls inside the dialog rather than running off the
                    // bottom with the Done button beyond reach.
                    let room = ui.ctx().content_rect().height() - 190.0;
                    crate::autoscroll::show(
                        ui,
                        egui::ScrollArea::vertical()
                        .max_height(room.max(120.0))
                        .auto_shrink([false, true]),
                        egui::Vec2b::new(false, true),
                        |ui| {
                            egui::Grid::new("shortcuts")
                                .num_columns(2)
                                .spacing([24.0, 8.0])
                                .show(ui, |ui| {
                                    for (keys, description) in super::keys::shortcuts(locale) {
                                        cell(ui, &keys, theme::semibold(13.0), palette.text);
                                        cell(
                                            ui,
                                            &description,
                                            theme::regular(13.5),
                                            palette.secondary,
                                        );
                                        ui.end_row();
                                    }
                                });
                        },
                    );
                    ui.add_space(16.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Done"), true).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::PremiumNeeded => {
                    theme::text(
                        ui,
                        gettext(locale, "This account cannot play music here"),
                        theme::bold(20.0),
                        palette.text,
                    );
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(gettext(
                                locale,
                                "Playback needs Spotify Premium. Free accounts can browse and search, but cannot play music through Spotifast.",
                            ))
                            .font(theme::regular(14.0))
                            .color(palette.secondary),
                        )
                        .wrap(),
                    );
                    ui.add_space(20.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "OK"), true).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
            }
        });
    app.dialog_rect = Some(response.response.rect);
    if response.should_close() {
        app.actions.push(Action::CloseDialog);
    }
}

// Keep button rows content-sized when the shared modal area last held a taller dialog.
fn buttons(ui: &mut egui::Ui, add_buttons: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
        Layout::right_to_left(Align::Center),
        add_buttons,
    );
}

fn duplicate_message(
    locale: Locale,
    playlist_name: &str,
    items: &[crate::api::models::PlayableItem],
    duplicate_uris: &[String],
) -> String {
    let mut seen = std::collections::HashSet::new();
    let names: Vec<&str> = items
        .iter()
        .filter(|item| duplicate_uris.iter().any(|uri| uri == item.uri()))
        .map(crate::api::models::PlayableItem::name)
        .filter(|name| seen.insert(*name))
        .collect();
    let one_item = items.len() == 1;
    let message = match names.as_slice() {
        [] if one_item => {
            // Translators: {playlist} is a playlist name.
            gettext(
                locale,
                "This song is already in “{playlist}”. Add it again?",
            )
        }
        [] => {
            // Translators: {playlist} is a playlist name.
            gettext(
                locale,
                "This song is already in “{playlist}”. Add them anyway?",
            )
        }
        [name] if one_item => {
            // Translators: {name} is a song name and {playlist} a playlist name.
            gettext(locale, "“{name}” is already in “{playlist}”. Add it again?")
                .replace("{name}", name)
                .into()
        }
        [name] => {
            // Translators: {name} is a song name and {playlist} a playlist name.
            gettext(
                locale,
                "“{name}” is already in “{playlist}”. Add them anyway?",
            )
            .replace("{name}", name)
            .into()
        }
        [first, second] => {
            // Translators: {first} and {second} are song names, {playlist} a playlist name.
            gettext(
                locale,
                "“{first}” and “{second}” are already in “{playlist}”. Add them anyway?",
            )
            .replace("{first}", first)
            .replace("{second}", second)
            .into()
        }
        [first, second, rest @ ..] => ngettext(
            locale,
            // Translators: {first} and {second} are song names, {count} is how many more songs are already in the playlist, and {playlist} is a playlist name.
            "“{first}”, “{second}”, and {count} more are already in “{playlist}”. Add them anyway?",
            "“{first}”, “{second}”, and {count} more are already in “{playlist}”. Add them anyway?",
            rest.len() as u32,
        )
        .replace("{first}", first)
        .replace("{second}", second)
        .replace("{count}", &rest.len().to_string())
        .into(),
    };
    message.replace("{playlist}", playlist_name)
}

fn text_field(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    locale: crate::i18n::Locale,
    id: &str,
    text: &mut String,
    hint: &str,
    focus: bool,
) -> egui::Response {
    let response = Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            super::widgets::text_edit(
                ui,
                locale,
                egui::TextEdit::singleline(text)
                    .id(egui::Id::new(id))
                    .hint_text(egui::RichText::new(hint).color(palette.dim))
                    .font(theme::regular(14.0))
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY),
            )
        })
        .inner;
    if focus && ui.memory(|memory| memory.focused().is_none()) {
        response.request_focus();
    }
    response
}

fn create_playlist(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let busy = app.playlist_busy;
    let Some(Dialog::CreatePlaylist {
        name,
        public,
        add_uris,
    }) = &mut app.dialog
    else {
        return;
    };
    theme::text(
        ui,
        gettext(locale, "New playlist"),
        theme::bold(20.0),
        palette.text,
    );
    ui.add_space(12.0);
    theme::text(
        ui,
        gettext(locale, "Name"),
        theme::medium(13.0),
        palette.secondary,
    );
    let field = text_field(
        ui,
        &palette,
        locale,
        "playlist-name",
        name,
        &gettext(locale, "My playlist"),
        true,
    );
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        super::widgets::switch(ui, &palette, &gettext(locale, "Public playlist"), public);
        theme::text(
            ui,
            gettext(locale, "Public playlist"),
            theme::regular(14.0),
            palette.text,
        );
    });
    if !add_uris.is_empty() {
        ui.add_space(6.0);
        let count = add_uris.len();
        theme::text(
            ui,
            ngettext(
                locale,
                // Translators: {count} is the number of songs.
                "{count} song will be added.",
                "{count} songs will be added.",
                count as u32,
            )
            .replace("{count}", &count.to_string()),
            theme::regular(13.0),
            palette.secondary,
        );
    }
    ui.add_space(20.0);
    let submit = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let name_value = name.trim().to_string();
    let public_value = *public;
    let uris = add_uris.clone();
    buttons(ui, |ui| {
        if busy {
            theme::spinner(ui, 18.0, palette.accent);
        } else {
            let create = theme::pill_button(ui, &palette, &gettext(locale, "Create"), true)
                .clicked()
                || submit;
            if create && !name_value.is_empty() {
                app.actions.push(Action::CreatePlaylist {
                    name: name_value.clone(),
                    public: public_value,
                    add_uris: uris.clone(),
                });
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        }
    });
}

fn create_named_item(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let (name, mixed) = match &mut app.dialog {
        Some(Dialog::CreateMixedPlaylist { name }) => (name, true),
        Some(Dialog::CreateLibraryFolder { name }) => (name, false),
        _ => return,
    };
    let title = if mixed {
        "New mixed playlist"
    } else {
        "New Library folder"
    };
    theme::text(ui, gettext(locale, title), theme::bold(20.0), palette.text);
    ui.add_space(12.0);
    let field = text_field(
        ui,
        &palette,
        locale,
        "new-named-item",
        name,
        &gettext(locale, "Name"),
        true,
    );
    ui.add_space(16.0);
    let submitted = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let name = name.trim().to_owned();
    buttons(ui, |ui| {
        if mixed && app.playlist_busy {
            theme::spinner(ui, 18.0, palette.accent);
        } else {
            if (theme::pill_button(ui, &palette, &gettext(locale, "Create"), true).clicked()
                || submitted)
                && !name.is_empty()
            {
                app.actions.push(if mixed {
                    Action::CreateMixedPlaylist(name)
                } else {
                    Action::CreateLibraryFolder(name)
                });
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        }
    });
}

fn blend_playlists(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let choices = app.library.playlists.get();
    let Some(Dialog::BlendPlaylists {
        name,
        first,
        second,
    }) = &mut app.dialog
    else {
        return;
    };
    theme::text(
        ui,
        gettext(locale, "Blend playlists"),
        theme::bold(20.0),
        palette.text,
    );
    theme::subtle(
        ui,
        &palette,
        &gettext(
            locale,
            "Alternate tracks from two Library playlists in a new private playlist.",
        ),
    );
    ui.add_space(12.0);
    text_field(
        ui,
        &palette,
        locale,
        "blend-name",
        name,
        &gettext(locale, "Blend name"),
        true,
    );
    for (id, value, label) in [
        ("first", first, "First playlist"),
        ("second", second, "Second playlist"),
    ] {
        let selected = choices
            .and_then(|playlists| playlists.iter().find(|playlist| playlist.id == *value))
            .map(|playlist| playlist.name.as_str());
        egui::ComboBox::from_id_salt(id)
            .selected_text(selected.unwrap_or(&gettext(locale, label)))
            .width(280.0)
            .show_ui(ui, |ui| {
                if let Some(playlists) = choices {
                    for playlist in playlists.iter() {
                        ui.selectable_value(value, playlist.id.clone(), &playlist.name);
                    }
                }
            });
    }
    ui.add_space(14.0);
    let Some(Dialog::BlendPlaylists {
        name,
        first,
        second,
    }) = &app.dialog
    else {
        return;
    };
    if app.playlist_busy {
        theme::spinner(ui, 18.0, palette.accent);
        return;
    }
    let ready =
        !name.trim().is_empty() && !first.is_empty() && !second.is_empty() && first != second;
    buttons(ui, |ui| {
        if ui
            .add_enabled_ui(ready, |ui| {
                theme::pill_button(ui, &palette, &gettext(locale, "Create"), true)
            })
            .inner
            .clicked()
        {
            app.actions.push(Action::BlendPlaylists {
                name: name.trim().into(),
                first: first.clone(),
                second: second.clone(),
            });
        }
        if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
            app.actions.push(Action::CloseDialog);
        }
    });
}

fn create_ai_playlist(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let Some(Dialog::CreateAiPlaylist {
        prompt,
        generating,
        error,
    }) = &mut app.dialog
    else {
        return;
    };
    theme::text(
        ui,
        gettext(locale, "AI playlist"),
        theme::bold(20.0),
        palette.text,
    );
    ui.add_space(10.0);
    let label = ui.label(gettext(locale, "Describe the music you want"));
    let field = Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            super::widgets::text_edit(
                ui,
                locale,
                egui::TextEdit::multiline(prompt)
                    .id(egui::Id::new("ai-playlist-prompt"))
                    .hint_text(gettext(locale, "Upbeat indie rock for a road trip"))
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .char_limit(crate::ai_playlist::PROMPT_LIMIT)
                    .interactive(!*generating)
                    .font(theme::regular(14.0))
                    .frame(egui::Frame::NONE),
            )
        })
        .inner
        .labelled_by(label.id);
    if !*generating && ui.memory(|memory| memory.focused().is_none()) {
        field.request_focus();
    }
    ui.add_space(8.0);
    ui.label(gettext(locale, "Your prompt is sent to Groq when configured, otherwise NVIDIA NIM. If Groq fails, NVIDIA is tried when configured."));
    if let Some(error) = error {
        ui.label(egui::RichText::new(error.as_str()).color(palette.danger));
    }
    ui.add_space(12.0);
    buttons(ui, |ui| {
        if *generating {
            theme::spinner(ui, 18.0, palette.accent);
            ui.label(gettext(locale, "Creating your playlist…"));
        } else {
            let prompt = prompt.trim();
            if ui
                .add_enabled_ui(!prompt.is_empty(), |ui| {
                    theme::pill_button(ui, &palette, &gettext(locale, "Create"), true)
                })
                .inner
                .clicked()
            {
                app.actions
                    .push(Action::GenerateAiPlaylist(prompt.to_owned()));
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        }
    });
}

fn add_playlist_songs(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let Some(Dialog::AddPlaylistSongs {
        playlist_id,
        import_link,
        query,
        request,
        results,
        add_error,
    }) = &mut app.dialog
    else {
        return;
    };
    let Some(page) = app.playlist_pages.get(playlist_id) else {
        return;
    };
    let Some(playlist) = page.playlist.get() else {
        return;
    };
    theme::text(
        ui,
        gettext(locale, "Add songs"),
        theme::bold(20.0),
        palette.text,
    );
    ui.add_space(10.0);
    let mut next_mode = *import_link;
    ui.horizontal(|ui| {
        for (mode, label) in [
            (false, gettext(locale, "Search")),
            (true, gettext(locale, "Import link")),
        ] {
            if theme::pill_button(ui, &palette, &label, mode == *import_link).clicked() {
                next_mode = mode;
            }
        }
    });
    if next_mode != *import_link {
        *import_link = next_mode;
        *request = None;
        *results = Loadable::NotLoaded;
        *add_error = None;
    }
    ui.add_space(8.0);
    if let Some(error) = add_error {
        ui.label(egui::RichText::new(error.as_str()).color(palette.danger));
    }
    let busy = page.pending_writes > 0 || app.playlist_busy;
    if busy {
        super::widgets::loading_row(ui, &palette, locale);
    }
    let field = text_field(
        ui,
        &palette,
        locale,
        "find-playlist-songs",
        query,
        &if *import_link {
            gettext(locale, "Paste a Spotify song or playlist link")
        } else {
            gettext(locale, "Search for a song")
        },
        true,
    );
    if field.changed() {
        *request = None;
        *results = Loadable::NotLoaded;
        *add_error = None;
    }
    ui.add_space(8.0);
    let link = crate::link::parse(query.trim());
    let track_link = link
        .as_deref()
        .filter(|uri| uri.starts_with("spotify:track:"));
    let playlist_link = link
        .as_deref()
        .is_some_and(|uri| uri.starts_with("spotify:playlist:"));
    let valid_link = track_link.is_some() || playlist_link;
    if *import_link && !query.trim().is_empty() && !valid_link {
        ui.label(gettext(locale, "Enter a Spotify song or playlist link."));
    }
    buttons(ui, |ui| {
        let label = if track_link.is_some() {
            gettext(locale, "Add link")
        } else if playlist_link || *import_link {
            gettext(locale, "Load playlist")
        } else {
            gettext(locale, "Find songs")
        };
        let can_submit =
            !busy && request.is_none() && !query.trim().is_empty() && (!*import_link || valid_link);
        let submit = ui.add_enabled_ui(can_submit, |ui| {
            theme::pill_button(ui, &palette, &label, true)
        });
        if can_submit
            && (submit.inner.clicked()
                || (field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))))
        {
            if let Some(uri) = track_link {
                let id = crate::util::uri_id(uri).unwrap_or_default().to_owned();
                let track = app.track_cache.get(&id).cloned().unwrap_or_else(|| {
                    crate::api::models::Track {
                        id: Some(id),
                        name: gettext(locale, "Spotify track").into_owned(),
                        uri: uri.to_owned(),
                        ..Default::default()
                    }
                });
                app.actions.push(Action::AddSongFromPicker {
                    playlist_id: playlist_id.clone(),
                    track: Box::new(track),
                });
            } else {
                app.actions
                    .push(Action::FindPlaylistSongs(query.trim().to_owned()));
            }
        }
        if theme::pill_button(ui, &palette, &gettext(locale, "Done"), false).clicked() {
            app.actions.push(Action::CloseDialog);
        }
    });
    ui.add_space(10.0);
    match results {
        Loadable::NotLoaded => {}
        Loadable::Loading => {
            super::widgets::skeleton_rows(ui, &palette, locale, 3);
        }
        Loadable::Failed(error) => {
            ui.label(egui::RichText::new(error.as_str()).color(palette.danger));
        }
        Loadable::Loaded(tracks) if tracks.is_empty() => {
            ui.label(gettext(locale, "No songs found"));
        }
        Loadable::Loaded(tracks) => {
            if playlist_link
                && ui
                    .add_enabled_ui(!busy, |ui| {
                        theme::pill_button(ui, &palette, &gettext(locale, "Add all songs"), true)
                    })
                    .inner
                    .clicked()
            {
                *add_error = None;
                app.actions.push(Action::AddToPlaylist {
                    playlist_id: playlist_id.clone(),
                    playlist_name: playlist.name.clone(),
                    items: tracks
                        .iter()
                        .cloned()
                        .map(crate::api::models::PlayableItem::Track)
                        .collect(),
                });
            }
            egui::ScrollArea::vertical().max_height(285.0).show_rows(
                ui,
                36.0,
                tracks.len(),
                |ui, range| {
                    for index in range {
                        let track = &tracks[index];
                        let added =
                            page.items.items.iter().any(|row| {
                                row.playable().is_some_and(|item| item.uri() == track.uri)
                            });
                        if ui
                            .push_id(index, |ui| {
                                ui.add_enabled_ui(!busy && !track.uri.is_empty(), |ui| {
                                    super::widgets::add_song_row(ui, &palette, locale, track, added)
                                })
                                .inner
                            })
                            .inner
                        {
                            app.actions.push(Action::AddSongFromPicker {
                                playlist_id: playlist_id.clone(),
                                track: Box::new(track.clone()),
                            });
                        }
                    }
                },
            );
        }
    }
}

fn add_queue_songs(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let Some(Dialog::AddQueueSongs {
        source,
        collection,
        query,
        request,
        results,
    }) = &mut app.dialog
    else {
        return;
    };
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            theme::text(
                ui,
                gettext(locale, "Add songs to queue"),
                theme::bold(20.0),
                palette.text,
            );
        },
        |ui| {
            if theme::pill_button(ui, &palette, &gettext(locale, "Done"), false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        },
    );
    ui.add_space(10.0);
    let choices = [
        (QueueSongSource::Search, gettext(locale, "Search")),
        (QueueSongSource::Playlists, gettext(locale, "Playlists")),
        (QueueSongSource::Albums, gettext(locale, "Albums")),
    ];
    if let Some(next) = super::widgets::chips(
        ui,
        &palette,
        &choices
            .each_ref()
            .map(|(source, label)| (*source, label.as_ref())),
        *source,
    ) && next != *source
    {
        *source = next;
        *collection = None;
        let page = match next {
            QueueSongSource::Search => None,
            QueueSongSource::Playlists => Some(Page::Home),
            QueueSongSource::Albums => Some(Page::Albums),
        };
        if let Some(page) = page {
            app.actions.push(Action::LoadQueueSongCollection(page));
        }
    }
    ui.add_space(10.0);

    if *source == QueueSongSource::Playlists && ui.available_width() >= 450.0 {
        let mut current = collection.clone();
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() * 0.32).clamp(138.0, 200.0);
            ui.allocate_ui_with_layout(
                egui::vec2(width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width);
                    if let Some(selected) = queue_playlist_choices(
                        ui,
                        &palette,
                        locale,
                        &app.library,
                        &mut app.actions,
                        app.network_reachable,
                        current.as_ref().map(|(page, _)| page),
                    ) {
                        current = Some(selected);
                    }
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                if let Some((page, name)) = &current {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(name)
                                .font(theme::bold(16.0))
                                .color(palette.text),
                        )
                        .truncate(),
                    );
                    ui.add_space(8.0);
                    queue_collection_tracks(app, ui, page.clone());
                } else {
                    ui.label(gettext(locale, "Choose a playlist to see its songs."));
                }
            });
        });
        if let Some(Dialog::AddQueueSongs { collection, .. }) = &mut app.dialog {
            *collection = current;
        }
        return;
    }

    if let Some((page, name)) = collection.clone() {
        if theme::soft_button(
            ui,
            &palette,
            Some(theme::Icon::ChevronLeft),
            &gettext(locale, "Back"),
            false,
        )
        .clicked()
        {
            *collection = None;
            return;
        }
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(name)
                    .font(theme::bold(16.0))
                    .color(palette.text),
            )
            .truncate(),
        );
        ui.add_space(8.0);
        queue_collection_tracks(app, ui, page);
        return;
    }

    match source {
        QueueSongSource::Search => {
            let field = text_field(
                ui,
                &palette,
                locale,
                "find-queue-songs",
                query,
                &gettext(locale, "Search for a song or paste a Spotify track link"),
                true,
            );
            if field.changed() {
                *request = None;
                *results = Loadable::NotLoaded;
            }
            ui.add_space(8.0);
            let can_submit = !query.trim().is_empty() && request.is_none();
            buttons(ui, |ui| {
                let search = ui.add_enabled_ui(can_submit, |ui| {
                    theme::pill_button(ui, &palette, &gettext(locale, "Find songs"), true)
                });
                if can_submit
                    && (search.inner.clicked()
                        || (field.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter))))
                {
                    app.actions
                        .push(Action::FindPlaylistSongs(query.trim().to_owned()));
                }
            });
            ui.add_space(10.0);
            match results {
                Loadable::NotLoaded => {}
                Loadable::Loading => super::widgets::skeleton_rows(ui, &palette, locale, 3),
                Loadable::Failed(error) => {
                    ui.label(egui::RichText::new(error.as_str()).color(palette.danger));
                }
                Loadable::Loaded(tracks) => {
                    let picked = ui
                        .push_id(query.as_str(), |ui| {
                            queue_track_results(ui, &palette, locale, tracks.iter())
                        })
                        .inner;
                    app.actions.extend(picked);
                }
            }
        }
        QueueSongSource::Playlists => {
            if let Some(selected) = queue_playlist_choices(
                ui,
                &palette,
                locale,
                &app.library,
                &mut app.actions,
                app.network_reachable,
                collection.as_ref().map(|(page, _)| page),
            ) {
                *collection = Some(selected);
            }
        }
        QueueSongSource::Albums => {
            let albums = &app.library.albums;
            let empty = gettext(locale, "No albums found");
            if let Some(index) = queue_collection_results(
                ui,
                &palette,
                "queue-albums",
                albums.items.len(),
                if albums.loaded_once { &empty } else { "" },
                None,
                |index| &albums.items[index].album.name,
            ) {
                let album = &albums.items[index].album;
                let page = Page::Album(album.id.clone());
                app.actions
                    .push(Action::LoadQueueSongCollection(page.clone()));
                *collection = Some((page, album.name.clone()));
            }
            app.actions.extend(queue_paging(
                ui,
                &palette,
                locale,
                Page::Albums,
                albums,
                app.network_reachable,
            ));
        }
    }
}

fn queue_playlist_choices(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    locale: Locale,
    library: &crate::model::Library,
    actions: &mut Vec<Action>,
    online: bool,
    selected: Option<&Page>,
) -> Option<(Page, String)> {
    match &library.playlists {
        Loadable::Loaded(playlists) => {
            let playlists = playlists
                .iter()
                .filter(|playlist| !playlist.id.is_empty() && !playlist.name.is_empty())
                .collect::<Vec<_>>();
            let empty = gettext(locale, "No playlists found");
            let index = queue_collection_results(
                ui,
                palette,
                "queue-playlists",
                playlists.len(),
                &empty,
                playlists.iter().position(
                    |playlist| matches!(selected, Some(Page::Playlist(id)) if id == &playlist.id),
                ),
                |index| &playlists[index].name,
            );
            if library.playlists_next.is_some() && paging_button(ui, palette, locale, "Load more") {
                actions.push(Action::LoadMore(Page::Home));
            } else if library.playlists_loading_since.is_some() {
                super::widgets::loading_row(ui, palette, locale);
            }
            let playlist = playlists.get(index?)?;
            let page = Page::Playlist(playlist.id.clone());
            if selected != Some(&page) {
                actions.push(Action::LoadQueueSongCollection(page.clone()));
            }
            Some((page, playlist.name.clone()))
        }
        Loadable::Failed(error) => {
            ui.label(error);
            if online && paging_button(ui, palette, locale, "Try again") {
                actions.push(Action::LoadQueueSongCollection(Page::Home));
            }
            None
        }
        _ => {
            if online {
                super::widgets::skeleton_rows(ui, palette, locale, 3);
            } else {
                ui.label(gettext(locale, "You're offline"));
            }
            None
        }
    }
}

fn queue_results_area(ui: &egui::Ui, id: &str) -> egui::ScrollArea {
    let max_height = (ui.ctx().content_rect().height() - 295.0).clamp(84.0, 680.0);
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(max_height)
        .min_scrolled_height(max_height)
}

fn queue_collection_results<'a>(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    id: &str,
    count: usize,
    empty: &str,
    selected: Option<usize>,
    name: impl Fn(usize) -> &'a str,
) -> Option<usize> {
    if count == 0 {
        if !empty.is_empty() {
            ui.label(empty);
        }
        return None;
    }
    let mut chosen = None;
    let height = 30.0;
    queue_results_area(ui, id).show_rows(ui, height, count, |ui, rows| {
        for index in rows {
            let response = ui
                .push_id(index, |ui| {
                    let label = egui::RichText::new(name(index))
                        .font(theme::medium(14.0))
                        .color(palette.text);
                    ui.add(
                        egui::Button::new(label)
                            .min_size(egui::vec2(0.0, height))
                            .selected(selected == Some(index))
                            .frame(selected == Some(index))
                            .wrap_mode(egui::TextWrapMode::Truncate),
                    )
                })
                .inner;
            if response.clicked() {
                chosen = Some(index);
            }
        }
    });
    chosen
}

fn queue_collection_tracks(app: &mut App, ui: &mut egui::Ui, page: Page) {
    let palette = app.palette;
    let locale = app.locale;
    let online = app.network_reachable;
    ui.push_id(&page, |ui| {
        let (picked, paging) = match &page {
            Page::Playlist(id) => {
                let Some(playlist) = app.playlist_pages.get(id) else {
                    return;
                };
                let tracks = playlist
                    .items
                    .items
                    .iter()
                    .filter_map(PlaylistItem::playable)
                    .filter_map(|item| match item {
                        PlayableItem::Track(track) => Some(track),
                        PlayableItem::Episode(_) => None,
                    });
                (
                    if playlist.items.loaded_once {
                        queue_track_results(ui, &palette, locale, tracks)
                    } else {
                        None
                    },
                    queue_paging(ui, &palette, locale, page.clone(), &playlist.items, online),
                )
            }
            Page::Album(id) => {
                let Some(album) = app.album_pages.get(id) else {
                    return;
                };
                if let Loadable::Failed(error) = &album.album {
                    ui.label(error);
                    if online && paging_button(ui, &palette, locale, "Try again") {
                        app.actions.push(Action::Reload(page.clone()));
                    }
                    return;
                }
                let picked = if album.tracks.loaded_once {
                    queue_track_results(ui, &palette, locale, album.tracks.items.iter())
                } else {
                    None
                };
                let paging = if matches!(album.album, Loadable::Loading) {
                    super::widgets::loading_row(ui, &palette, locale);
                    None
                } else {
                    queue_paging(ui, &palette, locale, page.clone(), &album.tracks, online)
                };
                (picked, paging)
            }
            _ => return,
        };
        app.actions.extend(picked);
        app.actions.extend(paging);
    });
}

fn queue_track_results<'a>(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    locale: Locale,
    tracks: impl Iterator<Item = &'a Track>,
) -> Option<Action> {
    let tracks = tracks
        .filter(|track| track.uri.starts_with("spotify:track:") && track.is_playable != Some(false))
        .collect::<Vec<_>>();
    if tracks.is_empty() {
        ui.label(gettext(locale, "No songs found"));
        return None;
    }
    let mut picked = None;
    queue_results_area(ui, "queue-song-results").show_rows(ui, 36.0, tracks.len(), |ui, rows| {
        for index in rows {
            let track = tracks[index];
            if ui
                .push_id(index, |ui| {
                    super::widgets::add_song_row(ui, palette, locale, track, false)
                })
                .inner
            {
                picked = Some(Action::AddToQueue {
                    uri: track.uri.clone(),
                    label: track.name.clone(),
                });
            }
        }
    });
    picked
}

fn paging_button(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    locale: Locale,
    label: &'static str,
) -> bool {
    theme::pill_button(ui, palette, &gettext(locale, label), false).clicked()
}

fn queue_paging<T>(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    locale: Locale,
    page: Page,
    list: &crate::model::PagedList<T>,
    online: bool,
) -> Option<Action> {
    if let Some(error) = &list.error {
        ui.label(error);
        return (online && paging_button(ui, palette, locale, "Try again"))
            .then_some(Action::Reload(page));
    }
    if list.loading {
        super::widgets::loading_row(ui, palette, locale);
    } else if online {
        if list.base_offset > 0 && paging_button(ui, palette, locale, "Show first songs") {
            return Some(Action::Reload(page));
        }
        if list.can_load_more() && paging_button(ui, palette, locale, "Load more") {
            return Some(Action::LoadMore(page));
        }
    } else if !list.loaded_once {
        ui.label(gettext(locale, "You're offline"));
    }
    None
}

fn edit_playlist(app: &mut App, ui: &mut egui::Ui) {
    let existing_image = if let Some(Dialog::EditPlaylist { id, .. }) = &app.dialog {
        app.library
            .playlists
            .get()
            .and_then(|playlists| playlists.iter().find(|playlist| &playlist.id == id))
            .and_then(|playlist| crate::api::models::pick_image(&playlist.images, 100))
            .map(str::to_owned)
    } else {
        None
    };
    let palette = app.palette;
    let locale = app.locale;
    let busy = app.playlist_busy;
    let Some(Dialog::EditPlaylist {
        cover,
        id,
        name,
        description,
        public,
    }) = &mut app.dialog
    else {
        return;
    };
    theme::text(
        ui,
        gettext(locale, "Edit details"),
        theme::bold(20.0),
        palette.text,
    );
    ui.add_space(12.0);
    egui::ScrollArea::vertical()
        .max_height((ui.ctx().content_rect().height() - 210.0).max(100.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(selected) = &cover.selection {
                    ui.ctx()
                        .include_bytes(selected.uri.clone(), selected.jpeg.clone());
                    ui.add(
                        egui::Image::new(selected.uri.clone())
                            .texture_options(crate::images::COVER_TEXTURE)
                            .fit_to_exact_size(egui::vec2(72.0, 72.0))
                            .alt_text(gettext(locale, "Selected playlist cover")),
                    );
                } else if let Some(url) = &existing_image {
                    ui.add(
                        egui::Image::new(url)
                            .texture_options(crate::images::COVER_TEXTURE)
                            .fit_to_exact_size(egui::vec2(72.0, 72.0))
                            .alt_text(gettext(locale, "Current playlist cover")),
                    );
                }
                ui.vertical(|ui| {
                    if cover.request.is_some() || cover.uploading.is_some() {
                        theme::spinner(ui, 18.0, palette.accent);
                        theme::text(
                            ui,
                            if cover.uploading.is_some() {
                                gettext(locale, "Uploading cover…")
                            } else {
                                gettext(locale, "Choosing cover…")
                            },
                            theme::regular(13.0),
                            palette.secondary,
                        );
                    } else {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Change cover"), false)
                            .clicked()
                        {
                            app.actions.push(Action::ChoosePlaylistCover(id.clone()));
                        }
                        if cover.selection.is_some()
                            && theme::pill_button(
                                ui,
                                &palette,
                                &gettext(locale, "Upload cover"),
                                true,
                            )
                            .clicked()
                        {
                            app.actions.push(Action::UploadPlaylistCover(id.clone()));
                        }
                    }
                });
            });
            if let Some(error) = &cover.error {
                ui.add(egui::Label::new(egui::RichText::new(error).color(palette.text)).wrap());
            }
            ui.add_space(10.0);
            theme::text(
                ui,
                gettext(locale, "Name"),
                theme::medium(13.0),
                palette.secondary,
            );
            text_field(
                ui,
                &palette,
                locale,
                "edit-name",
                name,
                &gettext(locale, "Playlist name"),
                true,
            );
            ui.add_space(10.0);
            theme::text(
                ui,
                gettext(locale, "Description"),
                theme::medium(13.0),
                palette.secondary,
            );
            Frame::new()
                .fill(palette.surface)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    super::widgets::text_edit(
                        ui,
                        locale,
                        egui::TextEdit::multiline(description)
                            .id(egui::Id::new("edit-description"))
                            .hint_text(
                                egui::RichText::new(gettext(locale, "Optional description"))
                                    .color(palette.dim),
                            )
                            .font(theme::regular(14.0))
                            .frame(egui::Frame::NONE)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                // Unknown shows as off; only a change of the switch is sent, so
                // a playlist nothing has described keeps whatever it was.
                let mut shown = public.unwrap_or(false);
                if super::widgets::switch(
                    ui,
                    &palette,
                    &gettext(locale, "Public playlist"),
                    &mut shown,
                )
                .changed()
                {
                    *public = Some(shown);
                }
                theme::text(
                    ui,
                    gettext(locale, "Public playlist"),
                    theme::regular(14.0),
                    palette.text,
                );
            });
        });
    ui.add_space(20.0);
    let id = id.clone();
    let busy = busy || cover.uploading.is_some() || cover.request.is_some();
    let name_value = name.trim().to_string();
    let description_value = description.trim().to_string();
    let public_value = *public;
    buttons(ui, |ui| {
        if busy {
            theme::spinner(ui, 18.0, palette.accent);
        } else {
            if theme::pill_button(ui, &palette, &gettext(locale, "Save"), true).clicked()
                && !name_value.is_empty()
            {
                app.actions.push(Action::UpdatePlaylist {
                    id: id.clone(),
                    name: name_value.clone(),
                    description: description_value.clone(),
                    public: public_value,
                });
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::duplicate_message;
    use crate::api::models::{PlayableItem, Track};
    use crate::i18n::Locale;

    fn song(uri: &str, name: &str) -> PlayableItem {
        PlayableItem::Track(Track {
            uri: uri.into(),
            name: name.into(),
            ..Default::default()
        })
    }

    #[test]
    fn duplicate_dialog_names_the_song() {
        let items = vec![song("spotify:track:honey", "Honey")];
        let message = duplicate_message(
            Locale::English,
            "The best music ever",
            &items,
            &["spotify:track:honey".into()],
        );

        assert_eq!(
            message,
            "“Honey” is already in “The best music ever”. Add it again?"
        );
    }

    #[test]
    fn duplicate_dialog_names_only_the_duplicates_in_a_selection() {
        let items = vec![
            song("spotify:track:honey", "Honey"),
            song("spotify:track:new", "New song"),
        ];
        let message = duplicate_message(
            Locale::English,
            "The best music ever",
            &items,
            &["spotify:track:honey".into()],
        );

        assert_eq!(
            message,
            "“Honey” is already in “The best music ever”. Add them anyway?"
        );
    }
}

/// A page's header cover, as large as the window allows, over the dimmed
/// page. A click anywhere, on the cover or around it, or Esc closes it.
fn cover_art(app: &mut App, ctx: &egui::Context, url: &str, shown: Option<&str>, title: &str) {
    let palette = app.palette;
    let side = cover_art_side(ctx.content_rect().size());
    let response = egui::Modal::new(egui::Id::new("cover-art"))
        .area(
            egui::Modal::default_area(egui::Id::new("cover-art"))
                .fade_in(!crate::motion::reduced(ctx)),
        )
        .frame(Frame::new().shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 40,
            spread: 0,
            color: palette.shadow,
        }))
        .backdrop_color(egui::Color32::from_black_alpha(if palette.dark {
            190
        } else {
            150
        }))
        .show(ctx, |ui| {
            let (rect, cover) =
                ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
            cover.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, title));
            super::widgets::paint_cover_with_thumbnail(
                ui,
                &palette,
                super::widgets::CoverSources {
                    requested: Some(url),
                    previous: shown,
                    ..Default::default()
                },
                rect,
                8.0,
                theme::Icon::Music,
                Some(app.backend.art()),
            );
            cover.clicked()
        });
    app.dialog_rect = Some(response.response.rect);
    if response.inner || response.should_close() {
        app.actions.push(Action::CloseDialog);
    }
}

/// The enlarged cover's side: as much of the window as leaves a margin
/// around it, and no larger than Spotify's largest artwork, 640 pixels wide.
fn cover_art_side(window: egui::Vec2) -> f32 {
    (window.x.min(window.y) - 96.0).clamp(120.0, 640.0)
}

#[cfg(test)]
mod cover_art_tests {
    use super::cover_art_side;

    #[test]
    fn the_enlarged_cover_fits_the_window_up_to_spotifys_largest_artwork() {
        assert_eq!(cover_art_side(egui::vec2(1240.0, 800.0)), 640.0);
        assert_eq!(cover_art_side(egui::vec2(760.0, 620.0)), 524.0);
        assert_eq!(cover_art_side(egui::vec2(100.0, 100.0)), 120.0);
    }
}
