//! Window layout: panels, overlays, keyboard shortcuts.

use std::sync::Arc;

pub mod artist;
mod browse;
pub mod collection;
pub(crate) mod devices;
mod dialogs;
pub(crate) mod friends;
pub mod home;
pub(crate) mod jam;
mod keys;
pub mod library;
mod live_events;
mod local_library;
pub mod login;
mod lyrics;
pub(crate) mod mini_player;
pub mod new_releases;
pub mod notes;
mod now_playing;
pub mod player_bar;
mod playlist_mix;
mod prerelease;
pub mod queue;
pub mod radio;
pub mod search;
pub mod settings;
pub mod show;
pub mod sidebar;
pub mod skin_cards;
mod soloist;
pub mod topbar;
mod update;
pub mod widgets;
pub mod winamp;

use egui::{Align2, Color32, Context, CornerRadius, Frame, Id, Margin, Rect, Stroke, vec2};

use crate::api::models::pick_image;
use crate::app::App;
use crate::backend::AuthStatus;
use crate::model::{Action, Loadable, LocalPage, Page, ToastKind};
use crate::theme::{self, Icon};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let ctx = &ctx;
    let local = app.settings.local_library_mode;
    if local {
        local_library::keys(app, ctx);
    } else {
        keys::handle(app, ctx);
        for path in winamp::dropped_skins(ctx) {
            app.actions.push(Action::InstallSkin(path));
        }
    }
    let signed_in = app.is_connected() && app.user.is_some();
    let connecting = matches!(app.auth, AuthStatus::Connecting | AuthStatus::Starting)
        || (app.is_connected() && app.user.is_none());
    if !local && !signed_in {
        player_bar::end_tint_session(ctx);
        login::show(app, ui, connecting);
        egui::Area::new(Id::new("signed-out-private-music"))
            .anchor(egui::Align2::LEFT_BOTTOM, vec2(16.0, -14.0))
            .show(ctx, |ui| {
                local_library::switcher(app, ui);
            });
        update::show(app, ctx);
        toasts(app, ctx, 20.0);
        caption_buttons(ui, &app.palette, app.locale);
        fastframe_titlebar::resize(ui);
        return;
    }
    let soloist_view = app.soloist_view();
    if !local && soloist_view != crate::app::SoloistView::App {
        player_bar::end_tint_session(ctx);
        if soloist_view == crate::app::SoloistView::Loading {
            login::show(app, ui, true);
        } else {
            soloist::onboarding(app, ui);
        }
        toasts(app, ctx, 20.0);
        caption_buttons(ui, &app.palette, app.locale);
        fastframe_titlebar::resize(ui);
        return;
    }
    #[cfg(feature = "milkdrop")]
    if !local && app.focus_until.is_none() && app.immersive() {
        if lyrics::immersive(app, ui) {
            player_bar::show(app, ui);
        }
        lyrics::immersive_click(app, ui);
        devices::popup(app, ctx);
        dialogs::show(app, ctx);
        toasts(app, ctx, theme::PLAYER_BAR_HEIGHT + 16.0);
        return;
    }
    if titlebar_spans_window(cfg!(target_os = "macos"), fastframe_titlebar::enabled()) {
        fastframe_titlebar::drag(
            ui,
            Rect::from_min_size(
                ui.max_rect().min,
                vec2(
                    ui.max_rect().width(),
                    theme::top_bar_height() + theme::titlebar_inset(ui.ctx()),
                ),
            ),
        );
    }
    if app.focus_until.is_some() {
        lyrics::album_backdrop(app, ui);
    } else if app.lyrics_fullscreen.is_some() {
        lyrics::fullscreen_background(app, ui);
    }
    player_bar::show(app, ui);
    if local {
        sidebar::show(app, ui);
        if !app.settings.sidebar_visible {
            local_library::switcher(app, ui);
        }
        central(app, ui);
    } else if let Some(deadline) = app.focus_until {
        queue::side_panel(app, ui);
        now_playing::focus(app, ui, deadline);
    } else if app.lyrics_fullscreen.is_some() {
        lyrics::fullscreen(app, ui);
    } else {
        sidebar::show(app, ui);
        if !app.settings.sidebar_visible {
            local_library::switcher(app, ui);
        }
        playback_side_panel(app, ui);
        if app.show_queue_panel && app.show_lyrics_panel && !playlist_mix::visible(app) {
            lyrics::side_panel(app, ui);
        }
        central(app, ui);
    }
    keep_room_for_panels(app, ctx);
    if !local {
        devices::popup(app, ctx);
    }
    dialogs::show(app, ctx);
    if !local {
        update::show(app, ctx);
    }
    widgets::drag_ghost(ctx, &app.palette, app.locale);
    toasts(app, ctx, theme::PLAYER_BAR_HEIGHT + 16.0);
    caption_buttons(ui, &app.palette, app.locale);
    fastframe_titlebar::resize(ui);
}

fn playback_side_panel(app: &mut App, ui: &mut egui::Ui) {
    let id = Id::new("playback-side-panel");
    let active = if playlist_mix::visible(app) {
        Some("playlist-mix-panel")
    } else if app.show_jam_panel {
        Some("jam-panel")
    } else if app.show_queue_panel {
        Some("queue-panel")
    } else if app.show_lyrics_panel {
        Some("lyrics-panel")
    } else if app.show_friends_panel {
        Some("friends-panel")
    } else if now_playing::visible(app) {
        Some("now-playing-panel")
    } else {
        None
    };
    let previous = ui.data(|data| data.get_temp::<&'static str>(id));
    if active.is_none() && previous.is_none() {
        for panel in [
            "playlist-mix-panel",
            "queue-panel",
            "lyrics-panel",
            "friends-panel",
            "jam-panel",
            "now-playing-panel",
        ] {
            ui.ctx()
                .animate_bool_with_time(Id::new(panel).with("animation"), false, 0.0);
        }
    }
    if let Some(active) = active
        && Some(active) != previous
    {
        // Only one of these panels owns this space. A direct tab switch
        // replaces the old panel without briefly reserving both widths.
        if let Some(previous) = previous {
            if previous != "lyrics-panel" || !app.show_lyrics_panel {
                ui.ctx()
                    .animate_bool_with_time(Id::new(previous).with("animation"), false, 0.0);
            }
            ui.ctx()
                .animate_bool_with_time(Id::new(active).with("animation"), true, 0.0);
        }
        ui.data_mut(|data| data.insert_temp(id, active));
    }
    match active.or(previous) {
        Some("playlist-mix-panel") => playlist_mix::show(app, ui),
        Some("queue-panel") => queue::side_panel(app, ui),
        Some("lyrics-panel") => lyrics::side_panel(app, ui),
        Some("friends-panel") => friends::side_panel(app, ui),
        Some("jam-panel") => jam::side_panel(app, ui),
        Some("now-playing-panel") => now_playing::show(app, ui),
        _ => {}
    }
    if active.is_none()
        && let Some(previous) = previous
        && ui
            .ctx()
            .animate_bool_responsive(Id::new(previous).with("animation"), false)
            <= 0.0
    {
        ui.data_mut(|data| data.remove::<&'static str>(id));
    }
}

/// The main window's narrowest width with these panels open: their least
/// widths and the page's.
fn main_min_width(page: f32, sidebar: bool, right_panel: bool) -> f32 {
    let sidebar = if sidebar { SIDEBAR_MIN_WIDTH } else { 0.0 };
    let right = if right_panel {
        theme::SIDE_PANEL_MIN_WIDTH
    } else {
        0.0
    };
    (sidebar + right + page).max(crate::window::MAIN_MIN_SIZE[0])
}

/// The sidebar's narrowest width.
pub(crate) const SIDEBAR_MIN_WIDTH: f32 = 210.0;

/// Raise the window's minimum width while the Queue or Lyrics panel is open,
/// so even at its narrowest the page beside the panels keeps the room its
/// top bar needs (#624), and lower it again once they close. Window managers
/// that tile ignore the minimum; the panels still give way there.
///
/// Full-screen lyrics draw no sidebar or side panel (an open queue becomes a
/// column inside them), so they ask for no room for them. A screen narrower
/// than the panels' minimum, such as a portrait monitor, then holds the
/// full-screen window without a minimum wider than itself (#783).
fn keep_room_for_panels(app: &App, ctx: &Context) {
    if crate::window::fixed_size() {
        return;
    }
    let panels = app.lyrics_fullscreen.is_none() && app.focus_until.is_none();
    let width = main_min_width(
        topbar::least_width(ctx),
        panels && app.settings.sidebar_visible,
        panels
            && (app.show_queue_panel
                || app.show_lyrics_panel
                || app.show_friends_panel
                || app.show_jam_panel
                || now_playing::visible(app)
                || playlist_mix::visible(app)),
    )
    .round();
    let id = Id::new("main-min-width");
    let sent = ctx.data(|data| data.get_temp::<f32>(id));
    // The window starts at MAIN_MIN_SIZE, so there is nothing to send until
    // the panels need more.
    if sent.unwrap_or(crate::window::MAIN_MIN_SIZE[0]) != width {
        ctx.data_mut(|data| data.insert_temp(id, width));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(
            width,
            crate::window::MAIN_MIN_SIZE[1],
        )));
    }
}

/// How a resizable side panel fits beside the page.
pub(crate) struct PanelFit {
    /// The widths the panel may take this frame.
    pub range: std::ops::RangeInclusive<f32>,
}

/// Fit a side panel between `range` and the page beside it. The panel gives
/// up width, down to its minimum, so the page keeps `room_for_page`, the
/// least its top bar needs (#624). The width chosen for the panel stays in
/// the settings and comes back once the window widens again.
///
/// `room` is what the panel and everything after it share.
pub(crate) fn yielding_panel(
    ctx: &Context,
    id: &str,
    range: std::ops::RangeInclusive<f32>,
    chosen: f32,
    room: f32,
) -> PanelFit {
    let (min, max) = range.into_inner();
    let max = max.min(room).max(min);
    let width = chosen.clamp(min, max);
    // egui remembers the width the panel last drew at. While nobody drags
    // its handle, hand it back the chosen width, either way: a resize made
    // elsewhere (the fullscreen queue column shares the queue width) shows
    // here too, and the panel never writes a stale width back over it.
    let id = Id::new(id);
    if !ctx.is_being_dragged(id.with("__resize"))
        && let Some(mut state) = egui::containers::panel::PanelState::load(ctx, id)
        && (state.outer_rect.width() - width).abs() > 0.5
    {
        state.outer_rect.set_width(width);
        ctx.data_mut(|data| data.insert_persisted(id, state));
    }
    PanelFit { range: min..=max }
}

/// Whether the person is dragging this panel's resize handle right now.
pub(crate) fn panel_dragged(ctx: &Context, id: &str) -> bool {
    ctx.is_being_dragged(Id::new(id).with("__resize"))
}

/// Keeps the most recent loading preview of each metadata type available to
/// the loaded hero as an artwork fallback. The fixed typed slot bounds this to
/// one playlist, album, artist, and show instead of scanning known metadata on
/// every loaded frame.
fn loading_preview<T>(
    ctx: &Context,
    key: &str,
    details: &Loadable<T>,
    known: impl FnOnce() -> Option<T>,
) -> Option<Arc<T>>
where
    T: Send + Sync + 'static,
{
    let memory_id = Id::new("collection-loading-preview");
    let key = Id::new(key);
    if details.get().is_some() {
        ctx.data(|data| data.get_temp::<(Id, Arc<T>)>(memory_id))
            .filter(|(stored_key, _)| *stored_key == key)
            .map(|(_, preview)| preview)
    } else {
        let preview = known().map(Arc::new);
        ctx.data_mut(|data| match &preview {
            Some(preview) => {
                data.insert_temp(memory_id, (key, Arc::clone(preview)));
            }
            None => data.remove::<(Id, Arc<T>)>(memory_id),
        });
        preview
    }
}

fn page_tint(app: &mut App) -> Option<Color32> {
    let page = app.page().clone();
    let image = match &page {
        Page::Playlist(id) => app
            .playlist_pages
            .get(id)
            .and_then(|page| page.playlist.get())
            .or_else(|| app.known_playlist(id))
            .and_then(|playlist| pick_image(&playlist.images, 64))
            .map(str::to_string),
        Page::Album(id) => app
            .album_pages
            .get(id)
            .and_then(|page| page.album.get())
            .or_else(|| app.known_album(id))
            .and_then(|album| pick_image(&album.images, 64))
            .map(str::to_string),
        Page::Artist(id) => app
            .artist_pages
            .get(id)
            .and_then(|page| page.artist.get())
            .or_else(|| app.known_artist(id))
            .and_then(|artist| pick_image(&artist.images, 64))
            .map(str::to_string),
        Page::Show(id) => app
            .show_pages
            .get(id)
            .and_then(|page| page.show.get())
            .or_else(|| app.known_show(id))
            .and_then(|show| pick_image(&show.images, 64))
            .map(str::to_string),
        Page::Radio(seed) => pick_image(&app.radio_images(seed), 64).map(str::to_string),
        Page::LikedSongs => {
            return app
                .settings
                .accent_from_art
                .then_some(Color32::from_rgb(0x50, 0x38, 0xc8));
        }
        _ => None,
    };
    if !app.settings.accent_from_art && image.is_some() {
        return None;
    }
    match image {
        Some(url) => app.tint_for(Some(&url)).or_else(|| app.now_playing_tint()),
        None => app.now_playing_tint(),
    }
}

fn central(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let local = app.settings.local_library_mode;
    let tint = (!local).then(|| page_tint(app)).flatten();
    egui::CentralPanel::default()
        .frame(Frame::new().fill(palette.window))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let page = if local {
                match app.local_page() {
                    LocalPage::Settings => Page::Settings,
                    LocalPage::Notes => Page::Notes,
                    _ => Page::PrivateMusic,
                }
            } else {
                app.page().clone()
            };
            let overview = matches!(
                page,
                Page::Home
                    | Page::Search
                    | Page::Browse
                    | Page::LiveEvents
                    | Page::MadeForYou
                    | Page::Settings
                    | Page::Queue
            );
            // The wash belongs to the page's hero, so it scrolls away with
            // it. The page's offset is known once it has been laid out, so
            // the previous frame's serves.
            let scrolled_id = Id::new(("page-scrolled", page.encode()));
            let scrolled = ui
                .ctx()
                .data(|data| data.get_temp::<f32>(scrolled_id))
                .unwrap_or(0.0);
            let countdown = matches!(&page, Page::Album(id)
                if app.album_pages.get(id).is_some_and(|page| page.prerelease.is_some()));
            // Countdown pages own their hero gradient. The generic artwork wash
            // otherwise leaves an unrelated color band behind the search bar.
            if !countdown && let Some((top, bottom)) = header_wash(&palette, overview, tint) {
                widgets::paint_vertical_gradient(ui, header_rect(rect, scrolled), top, bottom);
            }
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            // egui fades a scrolled page's edge into the panel's plain
            // colour, which shows as a pale band over a cover's tint; the
            // page casts a shadow under the header instead.
            ui.spacing_mut().scroll.fade.strength = 0.0;
            topbar::show(app, ui);
            // One banner at a time: a song that will not play matters more
            // than a slow app, which waits its turn.
            if !local && app.dialog.is_none() && page != Page::Settings {
                if app.soloist_waiting() {
                    soloist::banner(app, ui);
                } else if app.audio_key_banner {
                    audio_key_banner(app, ui);
                } else if app.slow_banner {
                    slow_banner(app, ui);
                }
            }
            let page_key = if local {
                format!("local:{:?}", app.local_page())
            } else {
                page.encode()
            };
            let settings_tab = (page == Page::Settings).then(|| settings::sidebar(app, ui));
            let opacity = crate::motion::change_opacity(
                ui.ctx(),
                Id::new("page-transition"),
                Id::new((&page_key, settings_tab)),
            );
            let mut area = egui::ScrollArea::vertical()
                .id_salt(if let Some(tab) = settings_tab {
                    Id::new(("page", &page_key, tab))
                } else {
                    Id::new(("page", &page_key))
                })
                .auto_shrink([false, false]);
            if let Some((_, offset)) = app.restore_scroll.take().filter(|(at, _)| *at == page_key) {
                area = area.vertical_scroll_offset(offset);
            }
            let scroll = crate::autoscroll::show(ui, area, egui::Vec2b::new(false, true), |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: widgets::PAGE_PADDING as i8,
                        right: widgets::PAGE_PADDING as i8,
                        top: 4,
                        bottom: 48,
                    })
                    .show(ui, |ui| {
                        ui.multiply_opacity(opacity);
                        ui.set_min_width(ui.available_width());
                        if !app.settings.sidebar_visible
                            && let Some(section) = media_section(&page, app.search.filter)
                        {
                            media_title(app, ui, section, 28.0);
                        }
                        match page {
                            Page::Home => home::show(app, ui),
                            Page::TopSongs => collection::top_songs(app, ui),
                            Page::NewReleases => new_releases::page(app, ui),
                            Page::Search => search::show(app, ui),
                            Page::Browse => browse::show(app, ui),
                            Page::LiveEvents => live_events::show(app, ui),
                            Page::MadeForYou => home::made_for_you_page(app, ui),
                            Page::SpotifyVideos => spotify_videos(app, ui),
                            Page::PrivateMusic => local_library::show(app, ui),
                            Page::LikedSongs => collection::liked(app, ui),
                            Page::Albums | Page::Artists | Page::Podcasts | Page::Episodes => {
                                library::show(app, ui, page)
                            }
                            Page::Playlist(id) => collection::playlist(app, ui, &id),
                            Page::Song(id) => collection::song(app, ui, &id),
                            Page::Album(id) => collection::album(app, ui, &id),
                            Page::Artist(id) => artist::show(app, ui, &id),
                            Page::Show(id) => show::show(app, ui, &id),
                            Page::Radio(seed) => radio::radio(app, ui, &seed),
                            Page::Queue => queue::page(app, ui),
                            Page::Settings => settings::show(app, ui),
                            Page::Notes | Page::Note(_) => notes::show(app, ui),
                        }
                    });
                if app.dialog.is_none() && !app.show_devices {
                    keys::scroll_page(ui);
                }
            });
            app.page_scroll = Some((page_key, scroll.state.offset.y));
            ui.ctx()
                .data_mut(|data| data.insert_temp(scrolled_id, scroll.state.offset.y));
            header_shadow(ui, scroll.inner_rect, scroll.state.offset.y, palette.dark);
        });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MediaSection {
    Music,
    Podcasts,
    Audiobooks,
    SpotifyVideos,
}

fn media_section(page: &Page, filter: crate::model::SearchFilter) -> Option<MediaSection> {
    match page {
        Page::Home => Some(MediaSection::Music),
        Page::Podcasts | Page::Episodes | Page::Show(_) => Some(MediaSection::Podcasts),
        Page::Search if filter == crate::model::SearchFilter::Audiobooks => {
            Some(MediaSection::Audiobooks)
        }
        Page::SpotifyVideos => Some(MediaSection::SpotifyVideos),
        _ => None,
    }
}

fn sidebar_media_title(app: &mut App, ui: &mut egui::Ui) {
    let section = media_section(app.page(), app.search.filter).unwrap_or(MediaSection::Music);
    media_title(app, ui, section, 23.0);
}

fn media_title(app: &mut App, ui: &mut egui::Ui, current: MediaSection, font_size: f32) {
    use crate::i18n::gettext;
    use crate::model::SearchFilter;
    use crate::theme::Icon;

    let palette = app.palette;
    let options = [
        (
            MediaSection::Music,
            gettext(app.locale, "Music"),
            Page::Home,
        ),
        (
            MediaSection::Podcasts,
            gettext(app.locale, "Podcasts"),
            Page::Podcasts,
        ),
        (
            MediaSection::Audiobooks,
            gettext(app.locale, "Audiobooks"),
            Page::Search,
        ),
        (
            MediaSection::SpotifyVideos,
            gettext(app.locale, "Video & Song DNA"),
            Page::SpotifyVideos,
        ),
    ];
    let title = &options
        .iter()
        .find(|(section, _, _)| *section == current)
        .unwrap()
        .1;
    ui.add_space(4.0);
    let response = ui.add(
        egui::Button::new((
            egui::RichText::new(title.as_ref())
                .font(theme::bold(font_size))
                .color(palette.text),
            Icon::ChevronDown.image(palette.secondary, 18.0),
        ))
        .frame_when_inactive(false)
        .min_size(vec2(0.0, 42.0)),
    );
    let accessible_name =
        gettext(app.locale, "Switch media section from {section}").replace("{section}", title);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &accessible_name)
    });
    egui::Popup::menu(&response)
        .frame(widgets::menu_frame(&palette))
        .show(|ui| {
            ui.set_min_width(176.0);
            for (section, label, page) in options {
                if widgets::menu_item(
                    ui,
                    &palette,
                    (section == current).then_some(Icon::Check),
                    &label,
                ) {
                    if section == MediaSection::Audiobooks {
                        app.actions
                            .push(Action::SetSearchFilter(SearchFilter::Audiobooks));
                    }
                    app.actions.push(Action::Open(page));
                }
            }
        });
    ui.add_space(8.0);
}

fn spotify_videos(app: &mut App, ui: &mut egui::Ui) {
    use crate::i18n::gettext;
    use crate::model::Loadable;
    use crate::theme::Icon;

    let palette = app.palette;
    let locale = app.locale;
    theme::text(
        ui,
        gettext(locale, "Music videos"),
        theme::bold(24.0),
        palette.text,
    );
    theme::subtle(
        ui,
        &palette,
        &gettext(
            locale,
            "Search independently and watch in your browser. Spotify playback is not synchronized.",
        ),
    );
    ui.add_space(8.0);
    ui.add(
        egui::TextEdit::singleline(&mut app.video_query)
            .hint_text(gettext(locale, "Enter a song and artist")),
    );
    let query = app.video_query.trim().to_owned();
    ui.horizontal_wrapped(|ui| {
        if let Some(url) = crate::music_videos::search_url(&query)
            && theme::soft_button(
                ui,
                &palette,
                Some(Icon::ExternalLink),
                &gettext(locale, "Search on YouTube"),
                false,
            )
            .clicked()
        {
            app.actions.push(Action::OpenUrl(url));
        }
        if crate::music_videos::configured()
            && !app.video_results.is_loading()
            && crate::music_videos::search_url(&query).is_some()
            && theme::soft_button(
                ui,
                &palette,
                Some(Icon::Search),
                &gettext(locale, "Find videos"),
                false,
            )
            .clicked()
        {
            app.actions.push(Action::SearchMusicVideos(query));
        }
    });
    if !crate::music_videos::configured() {
        theme::subtle(
            ui,
            &palette,
            "Set MEOWIFY_YOUTUBE_API_KEY to enable video results inside Meowify.",
        );
    }
    match &app.video_results {
        Loadable::Loading => {
            ui.spinner();
        }
        Loadable::Failed(error) => {
            theme::subtle(ui, &palette, error);
        }
        Loadable::Loaded(results) => {
            theme::subtle(
                ui,
                &palette,
                "Candidates from the last submitted search (unverified).",
            );
            if results.is_empty() {
                theme::subtle(ui, &palette, "No video candidates found.");
            }
            for video in results {
                ui.separator();
                theme::text(ui, video.title.as_str(), theme::medium(16.0), palette.text);
                theme::subtle(ui, &palette, &video.channel);
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::ExternalLink),
                    &gettext(locale, "Watch on YouTube"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::OpenUrl(video.watch_url.clone()));
                }
            }
        }
        Loadable::NotLoaded => {}
    }
    ui.add_space(20.0);
    ui.separator();
    theme::text(ui, "Song DNA", theme::bold(24.0), palette.text);
    theme::subtle(
        ui,
        &palette,
        "Audio feature estimates from ReccoBeats. Enter a ReccoBeats recording UUID; missing measurements are not estimated.",
    );
    ui.add(egui::TextEdit::singleline(&mut app.dna_query).hint_text("ReccoBeats recording UUID"));
    ui.horizontal_wrapped(|ui| {
        if crate::song_dna::is_recording_id(app.dna_query.trim())
            && !app.dna_result.is_loading()
            && theme::soft_button(
                ui,
                &palette,
                Some(Icon::AudioLines),
                "Look up Song DNA",
                false,
            )
            .clicked()
        {
            app.actions
                .push(Action::LookupSongDna(app.dna_query.trim().to_owned()));
        }
        if theme::soft_button(ui, &palette, Some(Icon::ExternalLink), "ReccoBeats", false).clicked()
        {
            app.actions
                .push(Action::OpenUrl("https://reccobeats.com/".into()));
        }
    });
    match &app.dna_result {
        Loadable::Loading => {
            ui.spinner();
        }
        Loadable::Failed(error) => {
            theme::subtle(ui, &palette, error);
        }
        Loadable::Loaded(dna) => {
            theme::subtle(
                ui,
                &palette,
                &format!(
                    "{} recording: {}",
                    crate::song_dna::SOURCE,
                    dna.recording_id
                ),
            );
            for (label, value) in [
                ("Acousticness", dna.acousticness),
                ("Danceability", dna.danceability),
                ("Energy", dna.energy),
                ("Instrumentalness", dna.instrumentalness),
                ("Liveness", dna.liveness),
                ("Speechiness", dna.speechiness),
                ("Valence", dna.valence),
            ] {
                ui.horizontal(|ui| {
                    theme::text(ui, label, theme::regular(13.0), palette.text);
                    if let Some(value) = value {
                        ui.add(
                            egui::ProgressBar::new(value)
                                .desired_width(100.0)
                                .show_percentage(),
                        );
                    } else {
                        theme::subtle(ui, &palette, "Unavailable");
                    }
                });
            }
            let notes = [
                "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
            ];
            let key = dna
                .key
                .and_then(|key| notes.get(key as usize).copied())
                .unwrap_or("Unavailable");
            let mode = match dna.mode {
                Some(0) => "Minor",
                Some(1) => "Major",
                _ => "Unavailable",
            };
            theme::subtle(ui, &palette, &format!("Key: {key} · Mode: {mode}"));
            for (label, value) in [("Tempo (BPM)", dna.tempo), ("Loudness (dB)", dna.loudness)] {
                theme::subtle(
                    ui,
                    &palette,
                    &format!(
                        "{label}: {}",
                        value.map_or_else(|| "Unavailable".into(), |value| format!("{value:.1}"))
                    ),
                );
            }
        }
        Loadable::NotLoaded => {}
    }
}

/// Where the "Why?" link of the slow-app banner leads.
const SLOW_BANNER_GUIDE: &str = "https://spotifast.rocks/troubleshooting/#rate-limits";
/// Where the "Why?" link of the audio-key banner leads.
pub const AUDIO_KEY_GUIDE: &str = "https://spotifast.rocks/troubleshooting/#audio-key";

/// A strip under the top bar suggesting a personal app, after Spotify
/// told the shared app, which only listeners signed in before 0.14.2 still
/// use, that it sent too many requests. It stays put while the
/// page scrolls, and goes when it is closed.
fn slow_banner(app: &mut App, ui: &mut egui::Ui) {
    use crate::i18n::gettext;
    let locale = app.locale;
    banner(
        app,
        ui,
        &gettext(locale, "Spotify is being slow on the shared sign-in."),
        &gettext(
            locale,
            "Spotifast no longer offers the shared sign-in, and Spotify can stop accepting it at any time. Register Spotifast and you won't have to wait.",
        ),
        false,
        vec![
            (
                gettext(locale, "Register Spotifast"),
                Action::OpenPersonalAppSetup,
            ),
            (
                // Translators: a button that opens a page explaining why
                // the banner it sits in appeared.
                gettext(locale, "Why?"),
                Action::OpenUrl(SLOW_BANNER_GUIDE.into()),
            ),
        ],
        Some(Action::CloseSlowBanner),
    );
}

/// A strip under the top bar after Spotify refused the key that decrypts a
/// song on this computer, offering another Spotify device, which fetches
/// its own audio, and the guide's explanation.
fn audio_key_banner(app: &mut App, ui: &mut egui::Ui) {
    use crate::i18n::gettext;
    let locale = app.locale;
    banner(
        app,
        ui,
        &gettext(
            locale,
            "Spotify won't let this computer play this song right now.",
        ),
        &gettext(
            locale,
            "Spotify refused the key that unlocks the audio. Spotifast can't fix that, but it sometimes clears up on its own. You can still play on your phone or another Spotify device.",
        ),
        false,
        vec![
            (
                gettext(locale, "Play on another device"),
                Action::PlayOnAnotherDevice,
            ),
            (
                gettext(locale, "Why?"),
                Action::OpenUrl(AUDIO_KEY_GUIDE.into()),
            ),
        ],
        Some(Action::CloseAudioKeyBanner),
    );
}

/// A notice under the top bar: a bold line, with a spinner while `busy`, a
/// sentence or two, its buttons with the main one first, and a close button
/// unless the notice goes by itself.
fn banner(
    app: &mut App,
    ui: &mut egui::Ui,
    title: &str,
    text: &str,
    busy: bool,
    buttons: Vec<(std::borrow::Cow<'static, str>, Action)>,
    close: Option<Action>,
) {
    use crate::i18n::gettext;
    let palette = app.palette;
    let locale = app.locale;
    Frame::new()
        .outer_margin(Margin {
            left: widgets::PAGE_PADDING as i8,
            right: widgets::PAGE_PADDING as i8,
            top: 0,
            bottom: 8,
        })
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin {
            left: 16,
            right: 6,
            top: 12,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if let Some(close) = close
                    && theme::icon_button(
                        ui,
                        Icon::X,
                        16.0,
                        palette.secondary,
                        palette.text,
                        &gettext(locale, "Close banner"),
                    )
                    .clicked()
                {
                    app.actions.push(close);
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    ui.horizontal(|ui| {
                        if busy {
                            theme::spinner(ui, 14.0, palette.accent);
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title)
                                    .font(theme::bold(14.0))
                                    .color(palette.text),
                            )
                            .wrap(),
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(text)
                                .font(theme::regular(13.0))
                                .color(palette.secondary),
                        )
                        .wrap(),
                    );
                    if !buttons.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for (index, (label, action)) in buttons.into_iter().enumerate() {
                                if theme::pill_button(ui, &palette, &label, index == 0).clicked() {
                                    app.actions.push(action);
                                }
                            }
                        });
                    }
                });
            });
        });
}

/// The gradient behind a page's header, top to bottom: the art's colour
/// blended into the window, stronger on a cover's own page than on an
/// overview, or else the palette's `tint` fading out, whose alpha is its
/// strength. `None` leaves the plain window.
fn header_wash(
    palette: &theme::Palette,
    overview: bool,
    art: Option<Color32>,
) -> Option<(Color32, Color32)> {
    if let Some(art) = art {
        let strength = if overview { 0.45 } else { 0.85 };
        return Some((blend(palette.window, art, strength), palette.window));
    }
    (palette.tint.a() > 0).then_some((palette.tint, Color32::TRANSPARENT))
}

/// Where the header's wash is painted: the top of the panel, moved up by
/// how far the page has scrolled, so it leaves with the hero.
fn header_rect(panel: Rect, scrolled: f32) -> Rect {
    Rect::from_min_size(
        panel.min - vec2(0.0, scrolled.max(0.0)),
        vec2(panel.width(), 340.0),
    )
}

/// The shadow the header casts on a page scrolled under it, deepening over
/// the first few points of scrolling. Dark in both themes, lighter over a
/// light page.
fn header_shadow(ui: &egui::Ui, page: Rect, scrolled: f32, dark: bool) {
    let depth = (scrolled / 24.0).clamp(0.0, 1.0);
    if depth <= 0.0 {
        return;
    }
    let strength = if dark { 110.0 } else { 36.0 };
    let rect = Rect::from_min_size(page.min, vec2(page.width(), 14.0));
    widgets::paint_vertical_gradient(
        ui,
        rect,
        egui::Color32::from_black_alpha((strength * depth) as u8),
        egui::Color32::TRANSPARENT,
    );
}

/// Without a native title bar, the top of every panel drags the window, not
/// only the page's top bar.
const fn titlebar_spans_window(on_macos: bool, custom_titlebar: bool) -> bool {
    on_macos || custom_titlebar
}

/// The room the top bar's own controls need beside the caption buttons: the
/// 760-point minimum with the default 250-point sidebar leaves 510 points.
const TOPBAR_MIN_CONTENT: f32 = 510.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct WindowControlsReservation {
    pub topbar_width: f32,
    pub topbar_top: f32,
    pub queue_top: f32,
    pub lyrics_top: f32,
}

/// The caption buttons on the right belong to the outermost header: the
/// queue's or the lyrics' when either panel is open, otherwise the top bar,
/// beside its controls or above them when the page is too narrow.
fn controls_reservation(
    footprint: fastframe_titlebar::Footprint,
    queue: bool,
    lyrics: bool,
    topbar_width: f32,
) -> WindowControlsReservation {
    let mut space = WindowControlsReservation {
        topbar_width: 0.0,
        topbar_top: 0.0,
        queue_top: 0.0,
        lyrics_top: 0.0,
    };
    if footprint.right <= 0.0 {
        return space;
    }
    if queue {
        space.queue_top = footprint.height;
    } else if lyrics {
        space.lyrics_top = footprint.height;
    } else {
        let reserve = footprint.reserve(topbar_width, TOPBAR_MIN_CONTENT);
        space.topbar_width = reserve.inline_width;
        space.topbar_top = reserve.push_down;
    }
    space
}

/// Left-hand Linux controls sit above the sidebar's navigation rows.
pub(super) fn linux_left_controls_inset(ctx: &egui::Context) -> f32 {
    if !cfg!(target_os = "linux") {
        return 0.0;
    }
    let footprint = fastframe_titlebar::footprint(ctx, theme::CUSTOM_TOP_BAR_HEIGHT);
    if footprint.left > 0.0 {
        footprint.height
    } else {
        0.0
    }
}

pub(super) fn window_controls_reservation(
    ctx: &egui::Context,
    queue: bool,
    lyrics: bool,
    topbar_width: f32,
) -> WindowControlsReservation {
    controls_reservation(
        fastframe_titlebar::footprint(ctx, theme::CUSTOM_TOP_BAR_HEIGHT),
        queue,
        lyrics,
        topbar_width,
    )
}

/// Draws the caption buttons over the window's top corners in the palette's
/// colours: Windows' glyphs in the secondary text colour, GNOME's round
/// buttons in the text colour on the hover surface.
fn caption_buttons(ui: &mut egui::Ui, palette: &theme::Palette, locale: crate::i18n::Locale) {
    use crate::i18n::gettext;
    let style = fastframe_titlebar::Style {
        icon: if cfg!(target_os = "linux") {
            palette.text
        } else {
            palette.secondary
        },
        button: palette.surface_hover,
        header_height: theme::CUSTOM_TOP_BAR_HEIGHT,
    };
    // Literal calls, so xgettext extracts each label.
    let minimize = gettext(locale, "Minimize");
    let maximize = gettext(locale, "Maximize");
    let restore = gettext(locale, "Restore");
    let close = gettext(locale, "Close");
    let labels = fastframe_titlebar::Labels {
        minimize: &minimize,
        maximize: &maximize,
        restore: &restore,
        close: &close,
    };
    fastframe_titlebar::controls(ui, &style, &labels);
}

pub fn blend(base: Color32, tint: Color32, amount: f32) -> Color32 {
    let a = egui::Rgba::from(base);
    let b = egui::Rgba::from(tint);
    let mixed = a * (1.0 - amount) + b * amount;
    let mut color = Color32::from(mixed);
    color[3] = 255;
    color
}

fn toasts(app: &mut App, ctx: &egui::Context, bottom_offset: f32) {
    if app.toasts.is_empty() {
        return;
    }
    let palette = app.palette;
    egui::Area::new(egui::Id::new("toasts"))
        .anchor(Align2::RIGHT_BOTTOM, vec2(-20.0, -bottom_offset))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for toast in &app.toasts {
                let age = toast.created.elapsed().as_secs_f32();
                let alpha = if age < 0.15 {
                    age / 0.15
                } else if age > 2.8 {
                    ((3.2 - age) / 0.4).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                ui.set_opacity(alpha);
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(theme::RADIUS))
                    .inner_margin(Margin::symmetric(14, 10))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 16,
                        spread: 0,
                        color: palette.shadow,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (icon, color) = match toast.kind {
                                ToastKind::Info => (Icon::CircleCheck, palette.accent),
                                ToastKind::Error => (Icon::CircleAlert, palette.danger),
                            };
                            theme::icon(ui, icon, 16.0, color);
                            // Laid out at its own width. The area
                            // remembers its size, so after a short toast a
                            // label left to wrap at the area's width broke
                            // long messages on every word.
                            let galley = ui.painter().layout(
                                toast.message.clone(),
                                theme::medium(13.5),
                                palette.text,
                                280.0,
                            );
                            ui.add(egui::Label::new(galley));
                        });
                    });
            }
        });
}

#[cfg(test)]
mod window_chrome_tests {
    use super::*;
    use fastframe_titlebar::Footprint;

    /// Windows' three buttons in its 48-point header.
    const BUTTONS: Footprint = Footprint {
        left: 0.0,
        right: 3.0 * 36.0 + 5.0,
        height: theme::CUSTOM_TOP_BAR_HEIGHT,
    };

    #[test]
    fn the_side_panels_drag_a_window_without_a_native_title_bar() {
        assert!(titlebar_spans_window(true, false));
        assert!(titlebar_spans_window(false, true));
        assert!(!titlebar_spans_window(false, false));
    }

    #[test]
    fn caption_space_belongs_to_the_outermost_header() {
        let values = |footprint, queue, lyrics| {
            let space = controls_reservation(footprint, queue, lyrics, f32::INFINITY);
            [
                space.topbar_width,
                space.topbar_top,
                space.queue_top,
                space.lyrics_top,
            ]
        };
        let [width, height] = [BUTTONS.right, BUTTONS.height];
        assert_eq!(values(BUTTONS, false, false), [width, 0.0, 0.0, 0.0]);
        assert_eq!(values(BUTTONS, true, false), [0.0, 0.0, height, 0.0]);
        assert_eq!(values(BUTTONS, false, true), [0.0, 0.0, 0.0, height]);
        assert_eq!(values(BUTTONS, true, true), [0.0, 0.0, height, 0.0]);
        // No buttons on the right: full screen, the native frame, macOS's
        // traffic lights, or a GNOME layout with them all on the left.
        let none = Footprint {
            left: 50.0,
            ..Footprint::default()
        };
        for (queue, lyrics) in [(false, false), (true, false), (false, true)] {
            assert_eq!(values(none, queue, lyrics), [0.0; 4]);
        }
    }

    #[test]
    fn minimum_windows_window_stacks_caption_space_above_the_topbar() {
        let available = 760.0 - 250.0;
        let space = controls_reservation(BUTTONS, false, false, available);
        assert_eq!(space.topbar_width, 0.0);
        assert_eq!(space.topbar_top, BUTTONS.height);

        let inline =
            controls_reservation(BUTTONS, false, false, TOPBAR_MIN_CONTENT + BUTTONS.right);
        assert_eq!(inline.topbar_width, BUTTONS.right);
        assert_eq!(inline.topbar_top, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page fades from its cover's colour while art tints the interface,
    /// otherwise from the palette's own wash, and from nothing when the
    /// palette has none.
    #[test]
    fn the_header_fades_from_the_art_or_the_palettes_wash() {
        let mut palette = theme::Palette::dark();
        assert_eq!(header_wash(&palette, false, None), None);

        let art = Color32::from_rgb(0x50, 0x38, 0xc8);
        let (page, _) = header_wash(&palette, false, Some(art)).unwrap();
        let (overview, _) = header_wash(&palette, true, Some(art)).unwrap();
        assert_eq!(page, blend(palette.window, art, 0.85));
        assert_eq!(overview, blend(palette.window, art, 0.45));

        palette.tint = Color32::from_black_alpha(24);
        assert_eq!(
            header_wash(&palette, false, None),
            Some((palette.tint, Color32::TRANSPARENT))
        );
        assert_eq!(
            header_wash(&palette, false, Some(art)).unwrap().0,
            page,
            "art wins over the wash"
        );
    }

    /// The wash sits at the top of an unscrolled page and leaves with the
    /// hero as the page scrolls, instead of staying behind the page.
    #[test]
    fn the_header_wash_scrolls_away_with_the_page() {
        let panel = Rect::from_min_size(egui::pos2(0.0, 80.0), vec2(800.0, 600.0));
        assert_eq!(header_rect(panel, 0.0).min, panel.min);
        assert_eq!(header_rect(panel, 0.0).width(), 800.0);
        assert_eq!(header_rect(panel, 120.0).min.y, panel.min.y - 120.0);
        assert_eq!(header_rect(panel, 120.0).max.y, panel.min.y + 220.0);
        assert!(
            header_rect(panel, 400.0).max.y < panel.min.y,
            "gone once scrolled past"
        );
        assert_eq!(
            header_rect(panel, -5.0).min,
            panel.min,
            "no overscroll bounce"
        );
    }

    /// The header casts a shadow only on a page scrolled under it, and it
    /// is black in both themes, never the page's own colour.
    #[test]
    fn the_header_shadow_appears_once_the_page_scrolls() {
        let ctx = egui::Context::default();
        let page = Rect::from_min_size(egui::pos2(0.0, 80.0), vec2(800.0, 600.0));
        let shadows = |scrolled: f32, dark: bool| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                header_shadow(ui, page, scrolled, dark);
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh.vertices.clone()),
                    _ => None,
                })
                .flatten()
                .collect::<Vec<_>>()
        };
        assert!(
            shadows(0.0, true).is_empty(),
            "nothing at the top of the page"
        );
        for dark in [true, false] {
            let vertices = shadows(40.0, dark);
            let top = vertices
                .iter()
                .find(|vertex| vertex.pos.y == page.top())
                .expect("a shadow along the page's top edge");
            assert!(top.color.a() > 0);
            assert_eq!((top.color.r(), top.color.g(), top.color.b()), (0, 0, 0));
        }
    }
}
