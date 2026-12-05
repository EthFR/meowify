use egui::{Frame, Margin, Sense, Ui, vec2};

use crate::app::App;
use crate::model::Action;
use crate::theme::{self, Icon};

#[derive(Clone, Debug, Default, Hash, PartialEq)]
enum View {
    #[default]
    Files,
    Folder(String),
    Playlist(String),
}

#[derive(Clone, Default)]
struct LibraryUi {
    view: View,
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

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    let id = ui.make_persistent_id("local-library-view");
    let mut state = ui
        .data(|data| data.get_temp::<LibraryUi>(id))
        .unwrap_or_default();
    let palette = app.palette;
    ui.painter().rect_filled(ui.max_rect(), 0.0, palette.window);
    ui.add_space(theme::titlebar_inset(ui.ctx()) + 10.0);
    Frame::new()
        .inner_margin(Margin::symmetric(16, 0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                switcher(app, ui);
                let settings = theme::icon_button(
                    ui,
                    Icon::Settings,
                    18.0,
                    palette.secondary,
                    palette.text,
                    "Appearance",
                );
                egui::Popup::menu(&settings)
                    .frame(super::widgets::menu_frame(&palette))
                    .show(|ui| {
                        let mut glass = app.settings.glass_backdrop;
                        if super::widgets::switch(ui, &palette, "Glass backdrops", &mut glass)
                            .changed()
                        {
                            app.actions.push(Action::SetGlassBackdrop(glass));
                        }
                        ui.label("Glass backdrops");
                    });
            });
            if let Some((path, _)) = &app.private_playing {
                ui.horizontal(|ui| {
                    theme::subtle(
                        ui,
                        &palette,
                        &path.file_name().unwrap_or_default().to_string_lossy(),
                    );
                    if ui.button("Stop").clicked() {
                        app.actions.push(Action::StopPrivateMusic);
                    }
                });
            }
            ui.add_space(10.0);
            egui::Panel::left("local-library-sidebar")
                .exact_size(218.0)
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(palette.panel)
                        .inner_margin(Margin::same(9)),
                )
                .show(ui, |ui| sidebar(app, ui, &mut state));
            Frame::new()
                .inner_margin(Margin::symmetric(16, 4))
                .show(ui, |ui| {
                    let opacity = crate::motion::change_opacity(
                        ui.ctx(),
                        id.with("page-opacity"),
                        egui::Id::new(&state.view),
                    );
                    ui.multiply_opacity(opacity);
                    egui::ScrollArea::vertical().show(ui, |ui| contents(app, ui, &mut state));
                });
        });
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

fn sidebar(app: &mut App, ui: &mut Ui, state: &mut LibraryUi) {
    let palette = app.palette;
    theme::text(ui, "Local library", theme::bold(17.0), palette.text);
    if theme::soft_button(
        ui,
        &palette,
        Some(Icon::Music),
        "All media",
        state.view == View::Files,
    )
    .clicked()
    {
        state.view = View::Files;
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("+ Playlist").clicked() {
            state.create = Some(false);
        }
        if ui.button("+ Folder").clicked() {
            state.create = Some(true);
        }
    });
    ui.add_space(8.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (name, playlists) in &app.settings.local_playlist_folders {
            let selected = state.view == View::Folder(name.clone());
            let label = format!("{name}\n{}", playlist_count(playlists.len()));
            let response = folder_row(ui, &palette, label, selected);
            if response.clicked() {
                state.view = View::Folder(name.clone());
            }
            if let Some(item) = response.dnd_release_payload::<PlaylistDrag>() {
                app.actions.push(Action::MovePrivatePlaylist {
                    playlist: item.0.clone(),
                    folder: Some(name.clone()),
                });
            }
        }
        let unfiled: Vec<_> = app
            .settings
            .local_playlists
            .keys()
            .filter(|name| {
                !app.settings
                    .local_playlist_folders
                    .values()
                    .any(|members| members.contains(*name))
            })
            .cloned()
            .collect();
        for name in unfiled {
            playlist_row(app, ui, state, name);
        }
    });
}

pub(super) fn folder_row(
    ui: &mut Ui,
    palette: &theme::Palette,
    label: String,
    selected: bool,
) -> egui::Response {
    let response = ui.add_sized(
        vec2(ui.available_width(), 49.0),
        egui::Button::image_and_text(Icon::Folder.image(palette.secondary, 20.0), label)
            .selected(selected),
    );
    if response.dnd_hover_payload::<PlaylistDrag>().is_some() {
        ui.painter().rect_stroke(
            response.rect,
            5.0,
            egui::Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    response
}

pub(super) fn playlist_count(count: usize) -> String {
    if count == 1 {
        "1 playlist".into()
    } else {
        format!("{count} playlists")
    }
}

fn playlist_row(app: &mut App, ui: &mut Ui, state: &mut LibraryUi, name: String) {
    let selected = state.view == View::Playlist(name.clone());
    let button =
        egui::Button::image_and_text(Icon::ListMusic.image(app.palette.secondary, 17.0), &name)
            .selected(selected)
            .sense(Sense::click_and_drag());
    let response = ui.add_sized(vec2(ui.available_width(), 32.0), button);
    response.dnd_set_drag_payload(PlaylistDrag(name.clone()));
    if response.clicked() {
        state.view = View::Playlist(name.clone());
    }
    response.context_menu(|ui| {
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
                    state.view = View::Folder(name);
                } else {
                    let folder = match &state.view {
                        View::Folder(folder) => Some(folder.clone()),
                        _ => None,
                    };
                    app.actions.push(Action::CreatePrivatePlaylist {
                        name: name.clone(),
                        folder,
                    });
                    state.view = View::Playlist(name);
                }
                state.create = None;
                state.name.clear();
            }
            if ui.button("Cancel").clicked() {
                state.create = None;
            }
        });
    }
    match state.view.clone() {
        View::Files => {
            theme::text(ui, "On this device", theme::bold(28.0), palette.text);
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
            for path in &app.private_music {
                let playing = app
                    .private_playing
                    .as_ref()
                    .is_some_and(|(active, _)| active == path);
                file_row(ui, &mut app.actions, &palette, path, playing, None);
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
                    state.view = View::Files;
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
                        playlist_row(app, ui, state, name);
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
                    state.view = View::Files;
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
