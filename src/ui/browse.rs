//! Browse destinations and a searchable list of music genres.

use egui::{Color32, CornerRadius, Rect, Sense, Ui, pos2, vec2};

use crate::app::App;
use crate::i18n::gettext;
use crate::model::{Action, Page, SearchFilter};
use crate::theme::{self, Icon, Palette};

use super::widgets;

const GAP: f32 = 10.0;
const GENRES: [(&str, &str); 52] = [
    ("Acoustic", "acoustic"),
    ("Afrobeats", "afrobeats"),
    ("Alternative", "alternative"),
    ("Ambient", "ambient"),
    ("Anime", "anime"),
    ("Arabic", "arabic"),
    ("Blues", "blues"),
    ("Bollywood", "bollywood"),
    ("Bossa Nova", "bossa nova"),
    ("Brazilian", "brazilian"),
    ("Classical", "classical"),
    ("Country", "country"),
    ("Dance", "dance"),
    ("Disco", "disco"),
    ("Drum and Bass", "drum and bass"),
    ("Dubstep", "dubstep"),
    ("EDM", "edm"),
    ("Electronic", "electronic"),
    ("Emo", "emo"),
    ("Folk", "folk"),
    ("Funk", "funk"),
    ("Gospel", "gospel"),
    ("Grunge", "grunge"),
    ("Hip-Hop", "hip hop"),
    ("House", "house"),
    ("Indie", "indie"),
    ("Indie Pop", "indie pop"),
    ("J-Pop", "j-pop"),
    ("Jazz", "jazz"),
    ("K-Pop", "k-pop"),
    ("Latin", "latin"),
    ("Lo-fi", "lo-fi"),
    ("Metal", "metal"),
    ("Musicals", "show tunes"),
    ("New Age", "new age"),
    ("Opera", "opera"),
    ("Pop", "pop"),
    ("Punk", "punk"),
    ("R&B", "r&b"),
    ("Reggae", "reggae"),
    ("Reggaeton", "reggaeton"),
    ("Rock", "rock"),
    ("Salsa", "salsa"),
    ("Singer-Songwriter", "singer-songwriter"),
    ("Soul", "soul"),
    ("Soundtracks", "soundtrack"),
    ("Synthwave", "synthwave"),
    ("Techno", "techno"),
    ("Trance", "trance"),
    ("Trap", "trap"),
    ("Tropical", "tropical"),
    ("World", "world"),
];

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    let palette = app.palette;
    let locale = app.locale;
    ui.label(
        egui::RichText::new(gettext(locale, "Browse all"))
            .font(theme::bold(30.0))
            .color(palette.text),
    );
    ui.add_space(10.0);
    let destinations = [
        (
            gettext(locale, "Music"),
            Icon::Music,
            [93, 120, 232],
            Action::Open(Page::Home),
        ),
        (
            gettext(locale, "Podcasts"),
            Icon::Mic,
            [173, 105, 199],
            Action::Open(Page::Podcasts),
        ),
        (
            gettext(locale, "Audiobooks"),
            Icon::Bookmark,
            [193, 132, 80],
            topic_search("fiction", SearchFilter::Audiobooks),
        ),
        (
            gettext(locale, "Made for you"),
            Icon::Sparkles,
            [66, 160, 150],
            Action::Open(Page::MadeForYou),
        ),
        (
            gettext(locale, "New releases"),
            Icon::Disc,
            [187, 93, 135],
            Action::Open(Page::NewReleases),
        ),
        (
            gettext(locale, "Live Events"),
            Icon::AudioLines,
            [119, 117, 197],
            Action::OpenUrl("https://open.spotify.com/concerts".into()),
        ),
        (
            gettext(locale, "Fitness"),
            Icon::TrendingUp,
            [89, 157, 102],
            topic_search("workout", SearchFilter::Playlists),
        ),
        (
            gettext(locale, "Spotify Videos"),
            Icon::ListVideo,
            [79, 147, 190],
            Action::Open(Page::SpotifyVideos),
        ),
    ];
    let width = tile_width(ui.available_width(), 190.0, 4);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for (label, icon, [r, g, b], action) in destinations {
            let arrow = if matches!(&action, Action::OpenUrl(_)) {
                Icon::ExternalLink
            } else {
                Icon::ChevronRight
            };
            let color = Color32::from_rgb(r, g, b);
            if tile(ui, &palette, width, &label, Some((icon, color)), arrow) {
                app.actions.push(action);
            }
        }
    });

    ui.add_space(22.0);
    theme::section_title(ui, &palette, &gettext(locale, "Genres"));
    let id = ui.make_persistent_id("browse-genre-filter");
    let mut filter = ui.data(|data| data.get_temp::<String>(id).unwrap_or_default());
    let field_width = ui.available_width().min(320.0);
    let response = widgets::search_field(
        ui,
        &palette,
        locale,
        id,
        &mut filter,
        &gettext(locale, "Find a genre"),
        field_width,
    );
    ui.data_mut(|data| data.insert_temp(id, filter.clone()));
    let filter = filter.trim().to_lowercase();
    let mut matches = GENRES
        .iter()
        .filter(|(label, term)| label.to_lowercase().contains(&filter) || term.contains(&filter))
        .peekable();
    ui.add_space(6.0);
    if matches.peek().is_none() {
        let use_genre = theme::soft_button(
            ui,
            &palette,
            Some(Icon::Search),
            &gettext(locale, "Search for this genre"),
            false,
        )
        .clicked();
        if (use_genre || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
            && let Some(query) = genre_query(&filter)
        {
            app.actions.push(topic_search(&query, SearchFilter::Songs));
        }
        return;
    }
    let width = tile_width(ui.available_width(), 128.0, 5);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for (label, term) in matches {
            if tile(ui, &palette, width, label, None, Icon::ChevronRight)
                && let Some(query) = genre_query(term)
            {
                app.actions.push(topic_search(&query, SearchFilter::Songs));
            }
        }
    });
}

fn genre_query(term: &str) -> Option<String> {
    let term = term.replace('"', "");
    let term = term.trim();
    (!term.is_empty()).then(|| format!("genre:\"{term}\""))
}

fn topic_search(query: &str, filter: SearchFilter) -> Action {
    Action::BrowseSearch {
        query: query.into(),
        filter,
    }
}

fn tile_width(room: f32, minimum: f32, max_columns: usize) -> f32 {
    let columns = (((room + GAP) / (minimum + GAP)).floor() as usize).clamp(1, max_columns);
    ((room - GAP * (columns - 1) as f32) / columns as f32)
        .floor()
        .max(0.0)
}

fn tile(
    ui: &mut Ui,
    palette: &Palette,
    width: f32,
    label: &str,
    artwork: Option<(Icon, Color32)>,
    arrow: Icon,
) -> bool {
    let height = if artwork.is_some() { 72.0 } else { 39.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if ui.is_rect_visible(rect) {
        let fill = theme::control_color(
            &response,
            palette.surface,
            palette.surface_hover,
            response.hovered() || response.has_focus(),
        );
        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
        let center = rect.center().y;
        let mut left = rect.left() + 12.0;
        if let Some((icon, color)) = artwork {
            let badge = Rect::from_center_size(pos2(left + 18.0, center), vec2(36.0, 36.0));
            ui.painter()
                .rect_filled(badge, CornerRadius::same(10), color);
            theme::paint_icon(ui, icon, badge, 20.0, Color32::WHITE);
            left = badge.right() + 9.0;
        }
        let right = (rect.right() - 32.0).max(left);
        let label = crate::bidi::layout(
            ui.painter(),
            label,
            theme::semibold(14.0),
            palette.text,
            right - left,
            1,
            Some('…'),
        );
        let label_rect = Rect::from_min_max(
            pos2(left, center - label.size().y / 2.0),
            pos2(right, center + label.size().y / 2.0),
        );
        ui.painter().galley(
            crate::bidi::galley_pos(label_rect, &label),
            label,
            palette.text,
        );
        let arrow_rect =
            Rect::from_center_size(pos2(rect.right() - 15.0, center), vec2(16.0, 16.0));
        theme::paint_icon(ui, arrow, arrow_rect, 14.0, palette.dim);
    }
    theme::focus_ring(ui, &response);
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browse_genres_use_the_catalogue_filter() {
        assert_eq!(genre_query("hip hop").as_deref(), Some("genre:\"hip hop\""));
        assert_eq!(genre_query(" \" "), None);
        assert!(GENRES.iter().all(|(_, term)| genre_query(term).is_some()));
    }

    #[test]
    fn browse_tiles_fit_narrow_and_wide_pages() {
        assert_eq!(tile_width(140.0, 190.0, 4), 140.0);
        assert_eq!(tile_width(500.0, 190.0, 4), 245.0);
        assert_eq!(tile_width(810.0, 190.0, 4), 195.0);
    }
}
