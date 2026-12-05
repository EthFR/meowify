use egui::{Sense, Ui, vec2};

use crate::app::App;
use crate::model::{Action, LocalPage as View};
use crate::theme::{self, Icon};

#[derive(Clone, Default)]
struct LibraryUi {
    name: String,
    create: Option<bool>,
    link: Option<String>,
}

#[derive(Clone)]
struct PlaylistDrag(String);

pub(super) fn switcher(app: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for (local, label) in [(true, "Local"), (false, "Online")] {
            let selected = app.settings.local_library_mode == local;
            let button = egui::Button::new(egui::RichText::new(label).font(theme::bold(17.0)))
                .selected(selected)
                .min_size(vec2(78.0, 37.0));
            if ui.add(button).clicked() && !selected {
                app.actions.push(Action::SetLocalLibraryMode(local));
            }
        }
    });
}

pub(super) fn keys(app: &mut App, ctx: &egui::Context) {
    use egui::{Key, Modifiers};
    let editing = ctx.text_edit_focused();
    ctx.input_mut(|input| {
        for (modifiers, key, action) in [
            (Modifiers::COMMAND, Key::F, Action::FocusSearch),
            (Modifiers::COMMAND, Key::B, Action::ToggleSidebar),
            (
                Modifiers::COMMAND,
                Key::Comma,
                Action::Open(crate::model::Page::Settings),
            ),
            (Modifiers::COMMAND, Key::W, Action::CloseWindow),
            (Modifiers::COMMAND, Key::Q, Action::Quit),
        ] {
            if input.consume_key(modifiers, key) {
                app.actions.push(action);
            }
        }
        if !editing && app.dialog.is_none() && input.consume_key(Modifiers::NONE, Key::Space) {
            app.actions.push(Action::TogglePlay);
        }
    });
}

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    let id = egui::Id::new("local-library-view");
    let mut state = ui
        .data(|data| data.get_temp::<LibraryUi>(id))
        .unwrap_or_default();
    let palette = app.palette;
    contents(app, ui, &mut state);
    if let Some(link) = &mut state.link {
        let mut done = false;
        let response = egui::Modal::new(id.with("import-link")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            theme::text(ui, "Add media from a link", theme::bold(20.0), palette.text);
            ui.label("Paste a direct HTTPS link to an MP3, FLAC, MP4 or WebM file.");
            ui.add(egui::TextEdit::singleline(link).desired_width(f32::INFINITY).hint_text("https://…"));
            let valid = crate::private_music::direct_media_url(link).is_some();
            if !link.trim().is_empty() && !valid {
                theme::subtle(ui, &palette, "A media file link is required. Spotify and YouTube pages use their own offline downloads.");
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(valid && !app.private_importing, egui::Button::new("Download")).clicked() {
                    app.actions.push(Action::ImportPrivateLink(link.trim().to_owned()));
                    done = true;
                }
                done |= ui.button("Cancel").clicked();
            });
        });
        if done || response.should_close() {
            state.link = None;
        }
    }
    ui.data_mut(|data| data.insert_temp(id, state));
}

pub(super) fn sidebar(app: &mut App, ui: &mut Ui) {
    let id = egui::Id::new("local-library-view");
    let mut state = ui
        .data(|data| data.get_temp::<LibraryUi>(id))
        .unwrap_or_default();
    let palette = app.palette;
    ui.horizontal(|ui| {
        theme::icon(ui, Icon::Library, 22.0, palette.secondary);
        theme::text(ui, "Library", theme::bold(15.0), palette.text);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::icon_button(
                ui,
                Icon::PanelLeft,
                16.0,
                palette.secondary,
                palette.text,
                "Hide sidebar",
            )
            .clicked()
            {
                app.actions.push(Action::ToggleSidebar);
            }
            if theme::icon_button(
                ui,
                Icon::ListMusic,
                16.0,
                palette.secondary,
                palette.text,
                if app.settings.sidebar_grid {
                    "List view"
                } else {
                    "Grid view"
                },
            )
            .clicked()
            {
                app.settings.sidebar_grid = !app.settings.sidebar_grid;
                app.actions.push(Action::SettingsChanged);
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button("+ Playlist").clicked() {
            state.create = Some(false);
            app.actions.push(Action::OpenLocalPage(View::Files));
        }
        if ui.button("+ Folder").clicked() {
            state.create = Some(true);
            app.actions.push(Action::OpenLocalPage(View::Files));
        }
    });
    ui.add_space(8.0);
    let mut entries: Vec<_> = app
        .settings
        .local_playlist_folders
        .keys()
        .map(|name| (true, name.clone(), format!("local-folder:{name}")))
        .chain(app.settings.local_playlists.keys().filter_map(|name| {
            let key = format!("local-playlist:{name}");
            (app.settings.library_card_pins.contains(&key)
                || !app
                    .settings
                    .local_playlist_folders
                    .values()
                    .any(|members| members.contains(name)))
            .then(|| (false, name.clone(), key))
        }))
        .collect();
    entries
        .sort_by_key(|(folder, _, key)| (!app.settings.library_card_pins.contains(key), !folder));
    egui::ScrollArea::vertical()
        .id_salt("sidebar-list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let card_size = grid_size(app, ui);
            let rows = |ui: &mut Ui| {
                for (folder, name, key) in entries {
                    if !folder {
                        playlist_row(app, ui, name, card_size);
                        continue;
                    }
                    let selected = app.local_page() == &View::Folder(name.clone());
                    let count = app.settings.local_playlist_folders[&name].len();
                    let response = library_card(
                        ui,
                        &palette,
                        LibraryCard {
                            title: &name,
                            subtitle: &app.locale.playlist_count(count as u32),
                            icon: Icon::Folder,
                            selected,
                            pinned: app.settings.library_card_pins.contains(&key),
                        },
                        card_size,
                    );
                    if response.clicked() {
                        app.actions
                            .push(Action::OpenLocalPage(View::Folder(name.clone())));
                    }
                    if let Some(item) = response.dnd_release_payload::<PlaylistDrag>() {
                        app.actions.push(Action::MovePrivatePlaylist {
                            playlist: item.0.clone(),
                            folder: Some(name.clone()),
                        });
                    }
                    egui::Popup::context_menu(&response)
                        .frame(super::widgets::menu_frame(&palette))
                        .show(|ui| {
                            ui.set_min_width(170.0);
                            pin_menu(app, ui, &key);
                            if super::widgets::menu_item(
                                ui,
                                &palette,
                                Some(Icon::Plus),
                                "Create playlist",
                            ) {
                                app.actions
                                    .push(Action::OpenLocalPage(View::Folder(name.clone())));
                                state.create = Some(false);
                            }
                            if super::widgets::menu_item(
                                ui,
                                &palette,
                                Some(Icon::Trash),
                                "Delete folder",
                            ) {
                                app.actions.push(Action::DeletePrivateFolder(name));
                            }
                        });
                }
            };
            if card_size.is_some() {
                ui.horizontal_wrapped(rows);
            } else {
                rows(ui);
            }
        });
    ui.data_mut(|data| data.insert_temp(id, state));
}

pub(super) fn grid_size(app: &App, ui: &Ui) -> Option<f32> {
    app.settings.sidebar_grid.then(|| {
        let width = ui.available_width();
        let columns = super::sidebar::grid_columns(width) as f32;
        (width - (columns - 1.0) * ui.spacing().item_spacing.x) / columns
    })
}

pub(super) struct LibraryCard<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub icon: Icon,
    pub selected: bool,
    pub pinned: bool,
}

pub(super) fn library_card(
    ui: &mut Ui,
    palette: &theme::Palette,
    card: LibraryCard<'_>,
    grid_size: Option<f32>,
) -> egui::Response {
    use egui::{Align2, Rect, pos2};
    let width = grid_size.unwrap_or_else(|| ui.available_width());
    let tile = grid_size.map_or(42.0, |width| (width - 12.0).max(1.0));
    let height = grid_size.map_or(52.0, |_| tile + 51.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Button,
            ui.is_enabled(),
            card.selected,
            format!("{} · {}", card.title, card.subtitle),
        )
    });
    let fill = theme::control_color(
        &response,
        egui::Color32::TRANSPARENT,
        palette.surface_hover,
        response.hovered() || card.selected,
    );
    ui.painter().rect_filled(rect, 7.0, fill);
    let art = Rect::from_min_size(rect.min + vec2(6.0, 5.0), vec2(tile, tile));
    super::widgets::paint_cover(ui, palette, None, art, 6.0, card.icon, None);
    if card.pinned {
        let marker = Rect::from_center_size(art.left_top() + vec2(10.0, 10.0), vec2(16.0, 16.0));
        ui.painter()
            .circle_filled(marker.center(), 8.0, palette.window);
        card_pin_icon(ui, palette, marker);
    }
    let left = if grid_size.is_some() {
        art.left()
    } else {
        art.right() + 9.0
    };
    let top = if grid_size.is_some() {
        art.bottom() + 5.0
    } else {
        art.top() + 4.0
    };
    let painter = ui.painter().with_clip_rect(rect.shrink(3.0));
    painter.text(
        pos2(left, top),
        Align2::LEFT_TOP,
        card.title,
        theme::semibold(14.0),
        palette.text,
    );
    painter.text(
        pos2(left, top + 19.0),
        Align2::LEFT_TOP,
        card.subtitle,
        theme::regular(12.0),
        palette.secondary,
    );
    if response.dnd_hover_payload::<PlaylistDrag>().is_some()
        || response
            .dnd_hover_payload::<crate::model::DragEntry>()
            .is_some()
    {
        ui.painter().rect_stroke(
            response.rect,
            5.0,
            egui::Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    theme::focus_ring(ui, &response);
    response
}

fn card_pin_icon(ui: &Ui, palette: &theme::Palette, marker: egui::Rect) {
    Icon::Pin
        .image(palette.accent, 10.0)
        .paint_at(ui, marker.shrink(3.0));
}

pub(super) fn pin_menu(app: &mut App, ui: &mut Ui, key: &str) {
    use crate::i18n::gettext;
    let pinned = app.settings.library_card_pins.contains(key);
    let label = gettext(app.locale, if pinned { "Unpin" } else { "Pin to top" });
    if super::widgets::menu_item(
        ui,
        &app.palette,
        Some(if pinned { Icon::PinOff } else { Icon::Pin }),
        &label,
    ) {
        app.actions
            .push(Action::ToggleLibraryCardPin(key.to_owned()));
    }
}

fn playlist_row(app: &mut App, ui: &mut Ui, name: String, card_size: Option<f32>) {
    let selected = app.local_page() == &View::Playlist(name.clone());
    let key = format!("local-playlist:{name}");
    let count = app.settings.local_playlists.get(&name).map_or(0, Vec::len);
    let response = library_card(
        ui,
        &app.palette,
        LibraryCard {
            title: &name,
            subtitle: &app.locale.liked_song_count(count as u32),
            icon: Icon::ListMusic,
            selected,
            pinned: app.settings.library_card_pins.contains(&key),
        },
        card_size,
    );
    response.dnd_set_drag_payload(PlaylistDrag(name.clone()));
    if response.clicked() {
        app.actions
            .push(Action::OpenLocalPage(View::Playlist(name.clone())));
    }
    egui::Popup::context_menu(&response)
        .frame(super::widgets::menu_frame(&app.palette))
        .show(|ui| {
            ui.set_min_width(170.0);
            pin_menu(app, ui, &key);
            if super::widgets::menu_item_enabled(
                ui,
                &app.palette,
                Some(Icon::Play),
                "Play",
                count > 0,
            ) {
                app.actions.push(Action::PlayPrivatePlaylist(name.clone()));
            }
            if ui.button("Move to library").clicked() {
                app.actions.push(Action::MovePrivatePlaylist {
                    playlist: name.clone(),
                    folder: None,
                });
                ui.close();
            }
            for folder in app.settings.local_playlist_folders.keys() {
                if ui.button(folder).clicked() {
                    app.actions.push(Action::MovePrivatePlaylist {
                        playlist: name.clone(),
                        folder: Some(folder.clone()),
                    });
                    ui.close();
                }
            }
        });
}

fn contents(app: &mut App, ui: &mut Ui, state: &mut LibraryUi) {
    let palette = app.palette;
    if let Some(folder) = state.create {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.name).hint_text(if folder {
                    "Folder name"
                } else {
                    "Playlist name"
                }),
            );
            let name = state.name.trim();
            let available = !name.is_empty()
                && if folder {
                    !app.settings.local_playlist_folders.contains_key(name)
                } else {
                    !app.settings.local_playlists.contains_key(name)
                };
            if ui
                .add_enabled(available, egui::Button::new("Create"))
                .clicked()
            {
                let name = name.to_owned();
                if folder {
                    app.actions.push(Action::CreatePrivateFolder(name.clone()));
                    app.actions.push(Action::OpenLocalPage(View::Folder(name)));
                } else {
                    let folder = match app.local_page() {
                        View::Folder(folder) => Some(folder.clone()),
                        _ => None,
                    };
                    app.actions.push(Action::CreatePrivatePlaylist {
                        name: name.clone(),
                        folder,
                    });
                    app.actions
                        .push(Action::OpenLocalPage(View::Playlist(name)));
                }
                state.create = None;
                state.name.clear();
            }
            if ui.button("Cancel").clicked() {
                state.create = None;
            }
        });
    }
    match app.local_page().clone() {
        View::Files | View::Search => {
            let searching = app.local_page() == &View::Search;
            theme::text(
                ui,
                if searching {
                    "Search local media"
                } else {
                    "On this device"
                },
                theme::bold(28.0),
                palette.text,
            );
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!app.private_importing, |ui| {
                    if ui.button("Add files").clicked() {
                        app.actions.push(Action::ImportPrivateMusic);
                    }
                    if ui.button("Add from link").clicked() {
                        state.link = Some(String::new());
                    }
                });
                if app.private_importing {
                    ui.spinner();
                }
            });
            if app.private_music.is_empty() && !app.private_importing {
                super::widgets::empty_state(
                    ui,
                    &palette,
                    Icon::Music,
                    "No media yet",
                    "Add audio or video files to your local library.",
                );
            }
            let query = app.local_search.trim().to_lowercase();
            let mut found = false;
            for path in app.private_music.iter().filter(|path| {
                !searching
                    || path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query)
            }) {
                found = true;
                let playing = app
                    .private_playing
                    .as_ref()
                    .is_some_and(|(active, _)| active == path);
                file_row(ui, &mut app.actions, &palette, path, playing, None);
            }
            if searching && !found && !app.private_music.is_empty() {
                theme::subtle(ui, &palette, "No matching local files.");
            }
        }
        View::Folder(folder) => {
            let members = app
                .settings
                .local_playlist_folders
                .get(&folder)
                .cloned()
                .unwrap_or_default();
            ui.horizontal(|ui| {
                if ui.button("‹ Library").clicked() {
                    app.actions.push(Action::OpenLocalPage(View::Files));
                }
                theme::text(ui, &folder, theme::bold(24.0), palette.text);
                if ui.button("+ Create").clicked() {
                    state.create = Some(false);
                }
            });
            let drop = ui
                .scope(|ui| {
                    if members.is_empty() {
                        super::widgets::empty_state(
                            ui,
                            &palette,
                            Icon::Folder,
                            "This folder is empty",
                            "Drag a playlist here or create one.",
                        );
                    }
                    for name in members {
                        playlist_row(app, ui, name, None);
                    }
                    let height =
                        (ui.ctx().content_rect().bottom() - ui.cursor().top() - 35.0).max(72.0);
                    ui.allocate_space(vec2(ui.available_width(), height));
                })
                .response;
            if let Some(item) = drop.dnd_release_payload::<PlaylistDrag>() {
                app.actions.push(Action::MovePrivatePlaylist {
                    playlist: item.0.clone(),
                    folder: Some(folder),
                });
            }
        }
        View::Playlist(playlist) => {
            let files = app
                .settings
                .local_playlists
                .get(&playlist)
                .cloned()
                .unwrap_or_default();
            ui.horizontal(|ui| {
                if ui.button("‹ Library").clicked() {
                    app.actions.push(Action::OpenLocalPage(View::Files));
                }
                theme::text(ui, &playlist, theme::bold(24.0), palette.text);
                let audio = files
                    .iter()
                    .any(|path| !crate::private_music::is_video(path));
                if ui.add_enabled(audio, egui::Button::new("Play")).clicked() {
                    app.actions
                        .push(Action::PlayPrivatePlaylist(playlist.clone()));
                }
                let add = ui.add_enabled(
                    !app.private_music.is_empty(),
                    egui::Button::new("+ Add media"),
                );
                egui::Popup::menu(&add).show(|ui| {
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for path in &app.private_music {
                                if ui
                                    .button(path.file_name().unwrap_or_default().to_string_lossy())
                                    .clicked()
                                {
                                    app.actions.push(Action::AddPrivatePlaylistFile {
                                        playlist: playlist.clone(),
                                        path: path.clone(),
                                    });
                                    ui.close();
                                }
                            }
                        });
                });
            });
            if files.is_empty() {
                super::widgets::empty_state(
                    ui,
                    &palette,
                    Icon::Music,
                    "No songs yet",
                    "Add files from your local library.",
                );
            }
            for (index, name) in files.iter().enumerate() {
                ui.push_id(index, |ui| {
                    if let Some(path) = app
                        .private_music
                        .iter()
                        .find(|path| path.file_name() == Some(name.as_os_str()))
                    {
                        let playing = app
                            .private_playing
                            .as_ref()
                            .is_some_and(|(active, _)| active == path);
                        file_row(
                            ui,
                            &mut app.actions,
                            &palette,
                            path,
                            playing,
                            Some((&playlist, index)),
                        );
                    } else {
                        ui.add_enabled(false, egui::Button::new(name.to_string_lossy()));
                    }
                });
            }
        }
        View::Settings | View::Notes => {}
    }
}

fn file_row(
    ui: &mut Ui,
    actions: &mut Vec<Action>,
    palette: &theme::Palette,
    path: &std::path::Path,
    playing: bool,
    playlist: Option<(&str, usize)>,
) {
    ui.horizontal(|ui| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let icon = if playing {
            Icon::Square
        } else {
            Icon::PlayFilled
        };
        if theme::soft_button(ui, palette, Some(icon), &name, playing).clicked() {
            actions.push(if playing {
                Action::StopPrivateMusic
            } else {
                Action::PlayPrivateMusic(path.to_owned())
            });
        }
        if let Some((playlist, index)) = playlist {
            if ui
                .add_enabled(index > 0, egui::Button::new("↑"))
                .on_hover_text("Move up")
                .clicked()
            {
                actions.push(Action::MovePrivatePlaylistFileUp {
                    playlist: playlist.to_owned(),
                    index,
                });
            }
            if ui
                .button("−")
                .on_hover_text("Remove from playlist")
                .clicked()
            {
                actions.push(Action::RemovePrivatePlaylistFile {
                    playlist: playlist.to_owned(),
                    index,
                });
            }
        }
    });
}
