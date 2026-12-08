//! Search live music events from ticket providers.

use crate::app::App;
use crate::i18n::gettext;
use crate::live_events::Source;
use crate::model::{Action, Loadable};
use crate::theme::{self, Icon};

use super::widgets;

pub(super) fn show(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.heading(gettext(app.locale, "Live Events"));
    ui.label("Search for an artist or event.");
    ui.add_space(10.0);
    let id = ui.make_persistent_id("live-event-query");
    let mut query = ui.data(|data| {
        data.get_temp::<String>(id)
            .unwrap_or_else(|| app.live_events.query.clone())
    });
    let response = widgets::search_field(
        ui,
        &palette,
        app.locale,
        id,
        &mut query,
        "Artist or event",
        ui.available_width().min(440.0),
    );
    ui.data_mut(|data| data.insert_temp(id, query.clone()));
    ui.horizontal(|ui| {
        for (source, label) in [
            (Source::Ticketmaster, "Ticketmaster"),
            (Source::SeatGeek, "SeatGeek"),
        ] {
            if ui
                .selectable_label(app.live_events.source == source, label)
                .clicked()
                && app.live_events.source != source
            {
                app.actions.push(Action::SearchLiveEvents {
                    query: query.trim().to_string(),
                    page: 0,
                    source,
                });
            }
        }
    });
    if (response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)))
        || theme::soft_button(
            ui,
            &palette,
            Some(Icon::Search),
            &gettext(app.locale, "Search"),
            false,
        )
        .clicked()
    {
        app.actions.push(Action::SearchLiveEvents {
            query,
            page: 0,
            source: app.live_events.source,
        });
    }
    ui.add_space(14.0);
    match &app.live_events.results {
        Loadable::NotLoaded => {
            ui.label("Enter an artist or event name to get started.");
        }
        Loadable::Loading => {
            widgets::loading_row(ui, &palette, app.locale);
        }
        Loadable::Failed(message) => {
            ui.label(message);
            if message.starts_with("Set ") {
                let url = match app.live_events.source {
                    Source::Ticketmaster => "https://developer.ticketmaster.com/",
                    Source::SeatGeek => "https://seatgeek.com/account/develop",
                };
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::ExternalLink),
                    "Get API credentials",
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::OpenUrl(url.into()));
                }
            }
        }
        Loadable::Loaded(page) => {
            if page.embedded.events.is_empty() {
                ui.label("No events found. Try another search.");
            }
            for event in &page.embedded.events {
                egui::Frame::new()
                    .fill(palette.surface)
                    .corner_radius(8)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.strong(&event.name);
                        let date = event
                            .dates
                            .start
                            .date
                            .as_deref()
                            .unwrap_or("Date to be announced");
                        let time = event.dates.start.time.as_deref().unwrap_or("");
                        ui.label(format!("{date}  {time}"));
                        if let Some(venue) = event.embedded.venues.first() {
                            let mut location = vec![venue.name.as_str()];
                            location.extend(venue.city.as_ref().map(|place| place.name.as_str()));
                            location.extend(venue.state.as_ref().map(|place| place.name.as_str()));
                            location
                                .extend(venue.country.as_ref().map(|place| place.name.as_str()));
                            ui.label(location.join(", "));
                        }
                        if let Some(url) = &event.url
                            && theme::soft_button(
                                ui,
                                &palette,
                                Some(Icon::ExternalLink),
                                "View tickets",
                                false,
                            )
                            .clicked()
                        {
                            app.actions.push(Action::OpenUrl(url.clone()));
                        }
                    });
                ui.add_space(8.0);
            }
            ui.horizontal(|ui| {
                if page.page.number > 0 && ui.button(gettext(app.locale, "Previous")).clicked() {
                    app.actions.push(Action::SearchLiveEvents {
                        query: app.live_events.query.clone(),
                        page: page.page.number - 1,
                        source: app.live_events.source,
                    });
                }
                if page.page.number + 1 < page.page.total_pages
                    && ui.button(gettext(app.locale, "Next")).clicked()
                {
                    app.actions.push(Action::SearchLiveEvents {
                        query: app.live_events.query.clone(),
                        page: page.page.number + 1,
                        source: app.live_events.source,
                    });
                }
            });
            ui.small(match app.live_events.source {
                Source::Ticketmaster => {
                    "Events provided by Ticketmaster and its participating ticketing sources."
                }
                Source::SeatGeek => "Events provided by SeatGeek.",
            });
        }
    }
}
