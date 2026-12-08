//! Native Spotify Jam handoff. Spotify remains the authority for membership.
use crate::app::App;
use crate::i18n::gettext;
use crate::model::Action;
use crate::theme::{self, Icon};
use egui::{Frame, Margin};

const SPOTIFY: &str = "https://open.spotify.com/";
pub(crate) const INVITE_ID: &str = "meowify-jam-invite";
const GUIDE: &str = "https://support.spotify.com/us/article/jam/";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Party,
    Members,
    Settings,
}

pub(super) fn side_panel(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let visible = app.show_jam_panel;
    let mut expanded = visible;
    let fit = super::yielding_panel(
        ui.ctx(),
        "jam-panel",
        theme::SIDE_PANEL_MIN_WIDTH..=560.0,
        app.settings.queue_width,
        ui.available_width() - super::topbar::least_width(ui.ctx()),
    );
    let response = egui::Panel::right("jam-panel")
        .resizable(true)
        .drag_to_open(false)
        .default_size(app.settings.queue_width)
        .size_range(fit.range)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::same(12)),
        )
        .show_collapsible(ui, &mut expanded, |ui| {
            if !visible {
                ui.disable();
            }
            let reservation =
                super::window_controls_reservation(ui.ctx(), true, false, ui.available_width());
            ui.add_space(reservation.queue_top);
            let mut close = false;
            egui::Sides::new().shrink_left().show(
                ui,
                |ui| {
                    theme::text(
                        ui,
                        gettext(locale, "Party / Jam"),
                        theme::bold(18.0),
                        palette.text,
                    );
                },
                |ui| {
                    close = theme::icon_button(
                        ui,
                        Icon::X,
                        18.0,
                        palette.secondary,
                        palette.text,
                        &gettext(locale, "Close"),
                    )
                    .clicked();
                },
            );
            if close {
                app.actions.push(Action::ToggleJamPanel);
            }
            let id = ui.make_persistent_id("jam-tab");
            let mut tab = ui.data(|d| d.get_temp::<Tab>(id)).unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                for (choice, label) in [
                    (Tab::Party, "Party"),
                    (Tab::Members, "Members"),
                    (Tab::Settings, "Settings"),
                ] {
                    ui.selectable_value(&mut tab, choice, gettext(locale, label));
                }
            });
            ui.data_mut(|d| d.insert_temp(id, tab));
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("jam-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| match tab {
                    Tab::Party => party(app, ui),
                    Tab::Members => members(app, ui),
                    Tab::Settings => settings(app, ui),
                });
        });
    if visible != expanded {
        app.actions.push(Action::ToggleJamPanel);
    }
    if let Some(response) = response {
        let width = response.response.rect.width();
        if visible
            && (width - app.settings.queue_width).abs() > 1.0
            && super::panel_dragged(ui.ctx(), "jam-panel")
        {
            app.settings.queue_width = width;
            app.actions.push(Action::SettingsChanged);
        }
    }
}

fn open(app: &mut App, ui: &mut egui::Ui, label: &'static str, url: &str) {
    if ui.button(gettext(app.locale, label)).clicked() {
        app.actions.push(Action::OpenUrl(url.to_owned()));
    }
}

fn party(app: &mut App, ui: &mut egui::Ui) {
    let locale = app.locale;
    ui.label(gettext(locale, "Native Spotify Jam"));
    ui.label(gettext(
        locale,
        "Start or join in Spotify. Meowify cannot yet confirm Jam membership.",
    ));
    open(app, ui, "Start a Jam in Spotify", SPOTIFY);
    ui.add_space(10.0);
    ui.label(gettext(locale, "Join a party"));
    let id = egui::Id::new(INVITE_ID);
    let mut invite = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
    ui.add(
        egui::TextEdit::singleline(&mut invite)
            .id(id)
            .hint_text(gettext(locale, "Paste a Spotify Jam invite"))
            .desired_width(ui.available_width())
            .char_limit(2048),
    );
    let url = crate::link::jam_invitation(&invite);
    if ui
        .add_enabled(
            url.is_some(),
            egui::Button::new(gettext(locale, "Copy invite")),
        )
        .clicked()
        && let Some(url) = &url
    {
        ui.ctx().copy_text(url.to_string());
    }
    if ui
        .add_enabled(
            url.is_some(),
            egui::Button::new(gettext(locale, "Open Jam invite")),
        )
        .clicked()
        && let Some(url) = url
    {
        app.actions.push(Action::OpenJamInvite(url.into()));
        invite.clear();
    }
    ui.data_mut(|d| d.insert_temp(id, invite));
    ui.separator();
    ui.label(gettext(locale, "Playback connection"));
    ui.label(gettext(
        locale,
        if app.local_ready {
            "Built-in player (librespot) connected"
        } else {
            "Built-in player not connected"
        },
    ));
    ui.label(gettext(locale, "Spotify Connect can change playback devices. Jam continuity after a transfer is not verified."));
    if ui
        .button(gettext(locale, "Choose playback device"))
        .clicked()
    {
        app.actions.push(Action::ToggleDevicesPopup);
    }
    if ui.button(gettext(locale, "Open playback queue")).clicked() {
        app.actions.push(Action::ToggleQueuePanel);
    }
    open(app, ui, "Jam help", GUIDE);
}

fn members(app: &mut App, ui: &mut egui::Ui) {
    ui.label(gettext(app.locale, "Participants and invitations"));
    ui.label(gettext(app.locale, "The native participant list is not available to Meowify. Use Spotify to invite or remove members, share a QR code, or leave the Jam."));
    open(app, ui, "Manage members in Spotify", SPOTIFY);
    open(app, ui, "Invitation instructions", GUIDE);
}

fn settings(app: &mut App, ui: &mut egui::Ui) {
    ui.label(gettext(app.locale, "Host permissions"));
    ui.label(gettext(
        app.locale,
        "Spotify owns these settings. Their current values cannot be read or changed from Meowify.",
    ));
    for label in [
        "Allow members to add songs",
        "Allow members to control playback",
        "Allow members to change volume",
        "Automatically invite nearby listeners",
    ] {
        ui.label(gettext(app.locale, label));
    }
    open(app, ui, "Manage permissions in Spotify", SPOTIFY);
    open(app, ui, "Host settings instructions", GUIDE);
    ui.separator();
    open(app, ui, "Leave or end Jam in Spotify", SPOTIFY);
}
