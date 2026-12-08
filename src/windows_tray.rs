//! The Windows notification icon and its Meowify desktop menu.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use egui::{Align, Layout, Ui, ViewportBuilder, ViewportCommand, WindowLevel, pos2, vec2};
use fastframe_tray::IconColour;
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

use crate::i18n::{Locale, gettext};
use crate::theme::{Icon, Palette};
use crate::ui::widgets;

const SIZE: egui::Vec2 = vec2(244.0, 228.0);

pub(crate) struct Tray {
    icon: TrayIcon,
    events: mpsc::Receiver<Event>,
    colour: IconColour,
}

pub(crate) enum Event {
    Show,
    Menu(egui::Pos2),
}

impl Tray {
    pub(crate) fn spawn(wake: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let result = make_icon(IconColour::Original).and_then(|icon| {
            TrayIconBuilder::new()
                .with_tooltip("Meowify")
                .with_icon(icon)
                .with_menu_on_left_click(false)
                .with_menu_on_right_click(false)
                .build()
                .map_err(|error| error.to_string())
        });
        let icon = match result {
            Ok(icon) => icon,
            Err(error) => {
                log::warn!("could not create the Windows notification icon: {error}");
                return None;
            }
        };
        let id = icon.id().clone();
        let (send, events) = mpsc::channel();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let TrayIconEvent::Click {
                id: clicked,
                position,
                button,
                button_state: MouseButtonState::Up,
                ..
            } = event
            else {
                return;
            };
            if clicked != id {
                return;
            }
            let event = match button {
                MouseButton::Left => Event::Show,
                MouseButton::Right => Event::Menu(menu_position(position.x, position.y)),
                MouseButton::Middle => return,
            };
            if send.send(event).is_ok() {
                wake();
            }
        }));
        Some(Self {
            icon,
            events,
            colour: IconColour::Original,
        })
    }

    pub(crate) fn is_shown(&self) -> bool {
        // An icon in the taskbar's closed overflow can lack a rectangle.
        true
    }

    pub(crate) fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    pub(crate) fn set_icon_colour(&mut self, colour: IconColour) {
        if self.colour != colour {
            self.colour = colour;
            if let Ok(icon) = make_icon(colour) {
                let _ = self.icon.set_icon(Some(icon));
            }
        }
    }
}

fn make_icon(colour: IconColour) -> Result<tray_icon::Icon, String> {
    let rgba = if colour == IconColour::Original {
        crate::util::app_icon_rgba(32)
    } else {
        let mut rgba = crate::util::tray_template_rgba(32);
        if colour == IconColour::White {
            for pixel in rgba.chunks_exact_mut(4) {
                pixel[..3].fill(255);
            }
        }
        rgba
    };
    tray_icon::Icon::from_rgba(rgba, 32, 32).map_err(|error| error.to_string())
}

fn menu_position(x: f64, y: f64) -> egui::Pos2 {
    let point = POINT {
        x: x as i32,
        y: y as i32,
    };
    // The tray event uses desktop pixels. Egui window positions use logical
    // points, and the work area leaves room for the Windows taskbar.
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut dpi_x = 96;
        let mut dpi_y = 96;
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) < 0 {
            dpi_x = 96;
        }
        let scale = dpi_x as f32 / 96.0;
        let mut position = pos2(x as f32 / scale, y as f32 / scale - SIZE.y);
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let work = info.rcWork;
            let left = work.left as f32 / scale;
            let top = work.top as f32 / scale;
            position.x = position
                .x
                .clamp(left, (work.right as f32 / scale - SIZE.x).max(left));
            position.y = position
                .y
                .clamp(top, (work.bottom as f32 / scale - SIZE.y).max(top));
        }
        position
    }
}

pub fn viewport(position: egui::Pos2) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title("Meowify tray menu")
        .with_position(position)
        .with_inner_size(SIZE)
        .with_min_inner_size(SIZE)
        .with_max_inner_size(SIZE)
        .with_maximized(false)
        .with_fullscreen(false)
        .with_decorations(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(true)
        .with_window_level(WindowLevel::AlwaysOnTop)
}

#[derive(Clone, Copy)]
pub(crate) enum Choice {
    Dismiss,
    ShowHide,
    Main,
    PlayPause,
    Next,
    Previous,
    Song,
    Quit,
}

#[derive(Clone)]
pub(crate) struct Menu {
    pub(crate) position: egui::Pos2,
    interaction: Arc<Mutex<Interaction>>,
}

#[derive(Default)]
struct Interaction {
    first_frame: Option<Instant>,
    was_focused: bool,
    choice: Option<Choice>,
}

pub(crate) struct State {
    pub(crate) locale: Locale,
    pub(crate) palette: Palette,
    pub(crate) hidden: bool,
    pub(crate) playing: bool,
    pub(crate) has_song: bool,
    pub(crate) queue_preview: Option<widgets::QueuePreview>,
}

impl Menu {
    pub(crate) fn new(position: egui::Pos2) -> Self {
        Self {
            position,
            interaction: Arc::default(),
        }
    }

    pub(crate) fn take_choice(&self) -> Option<Choice> {
        self.interaction
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .choice
            .take()
    }

    pub(crate) fn draw(&self, ui: &mut Ui, state: &State) {
        let ctx = ui.ctx().clone();
        let mut interaction = self.interaction.lock().unwrap_or_else(|p| p.into_inner());
        if interaction.first_frame.is_none() {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        let elapsed = interaction
            .first_frame
            .get_or_insert_with(Instant::now)
            .elapsed();
        let focus_grace = Duration::from_millis(350);
        let dismiss = ctx.input(|input| {
            interaction.was_focused |= input.viewport().focused == Some(true);
            input.viewport().close_requested()
                || input.key_pressed(egui::Key::Escape)
                || (interaction.was_focused
                    && input.viewport().focused == Some(false)
                    && elapsed >= focus_grace)
        });
        if !dismiss && elapsed < focus_grace {
            ctx.request_repaint_after(focus_grace.saturating_sub(elapsed));
        }
        let menu = egui::CentralPanel::default()
            .frame(widgets::menu_frame(&state.palette).shadow(egui::epaint::Shadow::NONE))
            .show(ui, |ui| self.items(ui, state))
            .inner;
        if let Some(choice) = menu.or(dismiss.then_some(Choice::Dismiss)) {
            interaction.choice = Some(choice);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }

    fn items(&self, ui: &mut Ui, state: &State) -> Option<Choice> {
        let State {
            locale,
            palette,
            hidden,
            playing,
            has_song,
            ..
        } = *state;
        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let rows = [
                (
                    Choice::ShowHide,
                    if hidden { Icon::Eye } else { Icon::EyeOff },
                    if hidden {
                        "Show Meowify"
                    } else {
                        "Hide Meowify"
                    },
                    true,
                ),
                (Choice::Main, Icon::Monitor, "Open main window", true),
                (
                    Choice::PlayPause,
                    if playing { Icon::Pause } else { Icon::Play },
                    if playing { "Pause" } else { "Play" },
                    true,
                ),
                (Choice::Next, Icon::SkipForward, "Next", has_song),
                (Choice::Previous, Icon::SkipBack, "Previous", has_song),
                (Choice::Song, Icon::Music, "Song actions", has_song),
                (Choice::Quit, Icon::LogOut, "Quit", true),
            ];
            let mut choice = None;
            for (index, (action, icon, label, enabled)) in rows.into_iter().enumerate() {
                if matches!(index, 2 | 6) {
                    widgets::menu_separator(ui, &palette);
                }
                let (response, clicked) = widgets::menu_item_response(
                    ui,
                    &palette,
                    Some(icon),
                    &gettext(locale, label),
                    enabled,
                    false,
                );
                if matches!(action, Choice::Next | Choice::Previous)
                    && let Some(preview) = &state.queue_preview
                {
                    response.on_hover_ui(|ui| preview.show(ui, &palette, locale));
                }
                if clicked {
                    choice = Some(action);
                }
            }
            choice
        })
        .inner
    }
}
