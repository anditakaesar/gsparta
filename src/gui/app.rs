use std::time::Instant;

use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, RichText, Sense, Stroke,
    TextStyle, Vec2, ViewportCommand,
};

use crate::gui::diagram::{
    InteractionState, draw_compact_diagram, draw_wide_diagram, led_preview_color,
};
use crate::gui::monitor::{LiveMonitor, MonitorEvent};
use crate::gui::reader::{ActiveProfileSnapshot, DataSource, ReadError, demo_snapshot};
use crate::protocol::{Colour, Mode, ModeConfig, ReportRate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiveConnection {
    Connecting,
    Connected,
    Disconnected,
}

enum RunMode {
    Demo {
        profile: Mode,
    },
    Live {
        monitor: Option<LiveMonitor>,
        state: LiveConnection,
        cached_configs: Option<[ModeConfig; 3]>,
    },
}

/// Read-only `egui` desktop inspector for Logitech G300 / G300s mice.
pub struct GspartaApp {
    mode: RunMode,
    snapshot: Option<ActiveProfileSnapshot>,
    error: Option<ReadError>,
    interaction: InteractionState,
    status_note: String,
    last_title: String,
}

impl GspartaApp {
    /// Construct the GUI app, installing SVG image loaders and typography once.
    pub fn new(cc: &eframe::CreationContext<'_>, demo_mode: bool, initial_mode: Mode) -> Self {
        Self::configure_context(&cc.egui_ctx);

        let mut app = Self {
            mode: RunMode::Demo {
                profile: initial_mode,
            },
            snapshot: None,
            error: None,
            interaction: InteractionState::default(),
            status_note: String::new(),
            last_title: String::new(),
        };

        if demo_mode {
            app.enter_demo(initial_mode);
        } else {
            app.enter_live(&cc.egui_ctx);
        }

        app
    }

    /// Construct an isolated instance for headless UI tests without accessing hardware.
    #[cfg(test)]
    pub fn for_tests(
        ctx: &egui::Context,
        initial: Result<ActiveProfileSnapshot, ReadError>,
    ) -> Self {
        Self::configure_context(ctx);
        match initial {
            Ok(snap) => match snap.source {
                DataSource::Demo => {
                    let profile = snap.mode;
                    Self {
                        mode: RunMode::Demo { profile },
                        snapshot: Some(snap),
                        error: None,
                        interaction: InteractionState::default(),
                        status_note: "Demo preview (click any button to test flash)".to_owned(),
                        last_title: String::new(),
                    }
                }
                DataSource::Hardware => Self {
                    mode: RunMode::Live {
                        monitor: None,
                        state: LiveConnection::Connected,
                        cached_configs: None,
                    },
                    snapshot: Some(snap),
                    error: None,
                    interaction: InteractionState::default(),
                    status_note: "Live hidraw monitor (read-only)".to_owned(),
                    last_title: String::new(),
                },
            },
            Err(err) => Self {
                mode: RunMode::Live {
                    monitor: None,
                    state: LiveConnection::Disconnected,
                    cached_configs: None,
                },
                snapshot: None,
                error: Some(err),
                interaction: InteractionState::default(),
                status_note: "Waiting for Logitech G300 / G300s...".to_owned(),
                last_title: String::new(),
            },
        }
    }

    fn configure_context(ctx: &egui::Context) {
        egui_extras::install_image_loaders(ctx);
        ctx.set_theme(egui::ThemePreference::System);
        ctx.all_styles_mut(|style| {
            style.text_styles = [
                (
                    TextStyle::Heading,
                    FontId::new(19.0, FontFamily::Proportional),
                ),
                (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(14.0, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(13.0, FontFamily::Monospace),
                ),
                (
                    TextStyle::Small,
                    FontId::new(12.0, FontFamily::Proportional),
                ),
            ]
            .into();
            style.animation_time = 0.12;
        });
    }

    fn enter_demo(&mut self, profile: Mode) {
        self.mode = RunMode::Demo { profile };
        self.error = None;
        self.interaction.clear_all_presses();
        self.snapshot = Some(demo_snapshot(profile));
        self.status_note = "Demo preview (click any button to test flash)".to_owned();
    }

    fn enter_live(&mut self, ctx: &egui::Context) {
        self.error = None;
        self.interaction.clear_all_presses();
        self.status_note = "Connecting to Logitech G300 / G300s...".to_owned();
        self.mode = RunMode::Live {
            monitor: Some(LiveMonitor::start(ctx.clone())),
            state: LiveConnection::Connecting,
            cached_configs: None,
        };
    }

    fn drain_monitor_events(&mut self, now: Instant) -> bool {
        let events = match &self.mode {
            RunMode::Live {
                monitor: Some(monitor),
                ..
            } => monitor.drain_events(),
            _ => return false,
        };
        if events.is_empty() {
            return false;
        }
        for event in events {
            self.apply_monitor_event(event, now);
        }
        true
    }

    fn apply_monitor_event(&mut self, event: MonitorEvent, now: Instant) {
        let RunMode::Live {
            state,
            cached_configs,
            ..
        } = &mut self.mode
        else {
            return;
        };

        match event {
            MonitorEvent::Synced {
                status,
                configs,
                has_mouse_stream,
            } => {
                let active_cfg = configs[status.mode as usize].clone();
                *cached_configs = Some(configs);
                *state = LiveConnection::Connected;
                self.snapshot = Some(ActiveProfileSnapshot::new(
                    status.mode,
                    active_cfg,
                    status.active_dpi_slot,
                    DataSource::Hardware,
                ));
                self.error = None;
                self.status_note = if has_mouse_stream {
                    "Live hidraw monitor (read-only)".to_owned()
                } else {
                    "Live monitor (mouse button stream unavailable)".to_owned()
                };
            }
            MonitorEvent::StatusChanged { status, pulsed } => {
                if let Some(configs) = cached_configs.as_ref() {
                    let active_cfg = configs[status.mode as usize].clone();
                    self.snapshot = Some(ActiveProfileSnapshot::new(
                        status.mode,
                        active_cfg,
                        status.active_dpi_slot,
                        DataSource::Hardware,
                    ));
                }
                self.interaction.trigger_pulse(pulsed, now);
            }
            MonitorEvent::ButtonsChanged { held, pulsed } => {
                self.interaction.set_held(held);
                self.interaction.trigger_pulse(pulsed, now);
            }
            MonitorEvent::Disconnected(err) => {
                *state = LiveConnection::Disconnected;
                self.interaction.clear_hardware_presses();
                self.error = Some(err);
                self.status_note = "Waiting for Logitech G300 / G300s...".to_owned();
            }
        }
    }

    fn sync_window_title(&mut self, ctx: &egui::Context) {
        let title = match &self.snapshot {
            Some(snap) if snap.source == DataSource::Demo => {
                format!("gsparta — Mode {} (Demo)", snap.mode)
            }
            Some(snap) => match snap.active_dpi() {
                Some(dpi) => format!("gsparta — Mode {} ({dpi} DPI)", snap.mode),
                None => format!("gsparta — Mode {}", snap.mode),
            },
            None => "gsparta — Logitech G300 / G300s".to_owned(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let mut start_live = false;
        let mut switch_demo_mode = None;

        egui::Panel::top("header")
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(14, 10)))
            .show(ui, |ui| {
                let draw_left = |ui: &mut egui::Ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        if let Some(snap) = &self.snapshot {
                            draw_mode_badge(ui, snap.mode);

                            if snap.source == DataSource::Demo {
                                draw_tag_pill(ui, "Demo");
                            }

                            ui.separator();
                            draw_led_indicator(ui, snap.config.colour());

                            ui.separator();
                            let rate_text = snap.config.report_rate().map_or_else(
                                || "Unknown Hz".to_owned(),
                                |r: ReportRate| format!("{} Hz", r.hz()),
                            );
                            ui.label(RichText::new(rate_text).strong());

                            if let Some(dpi) = snap.active_dpi() {
                                ui.separator();
                                ui.label(RichText::new(format!("{dpi} DPI")).strong());
                            }
                        } else {
                            ui.heading("Logitech G300 / G300s");
                        }
                    });
                };

                let mut draw_right = |ui: &mut egui::Ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        match &self.mode {
                            RunMode::Demo { profile } => {
                                for mode in Mode::ALL {
                                    let selected = *profile == mode;
                                    if ui.selectable_label(selected, mode.to_string()).clicked()
                                        && !selected
                                    {
                                        switch_demo_mode = Some(mode);
                                    }
                                }
                                ui.separator();
                                if ui.button("Live Monitor").clicked() {
                                    start_live = true;
                                }
                            }
                            RunMode::Live { state, .. } => {
                                draw_live_status_badge(ui, *state);
                            }
                        }
                    });
                };

                if ui.available_width() >= 600.0 {
                    egui::Sides::new().show(ui, draw_left, |ui| draw_right(ui));
                } else {
                    draw_left(ui);
                    ui.add_space(6.0);
                    draw_right(ui);
                }
            });

        if let Some(mode) = switch_demo_mode {
            self.enter_demo(mode);
        }
        if start_live {
            self.enter_live(ui.ctx());
        }
    }

    fn draw_bottom_bar(&self, ui: &mut egui::Ui) {
        egui::Panel::bottom("dpi_status")
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(14, 8)))
            .show(ui, |ui| {
                let draw_left = |ui: &mut egui::Ui| {
                    if let Some(snap) = &self.snapshot {
                        draw_dpi_summary(ui, &snap.config, snap.active_dpi_slot);
                    } else {
                        ui.label(
                            RichText::new(&self.status_note)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        );
                    }
                };
                let draw_right = |ui: &mut egui::Ui| {
                    if self.snapshot.is_some() {
                        ui.label(
                            RichText::new(&self.status_note)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        );
                    }
                };

                if ui.available_width() >= 680.0 {
                    egui::Sides::new().show(ui, draw_left, draw_right);
                } else {
                    draw_left(ui);
                    if self.snapshot.is_some() {
                        ui.add_space(4.0);
                        draw_right(ui);
                    }
                }
            });
    }

    fn draw_central(&mut self, ui: &mut egui::Ui, now: Instant) {
        let mut open_demo = false;
        let is_demo = matches!(self.mode, RunMode::Demo { .. });
        let is_connecting = matches!(
            self.mode,
            RunMode::Live {
                state: LiveConnection::Connecting,
                ..
            }
        );

        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(16, 12)))
            .show(ui, |ui| {
                if let Some(snap) = &self.snapshot {
                    if let Some(err) = &self.error {
                        draw_inline_error_banner(ui, err);
                        ui.add_space(8.0);
                    }

                    let avail = ui.available_size();
                    if avail.x >= 700.0 && avail.y >= 390.0 {
                        draw_wide_diagram(ui, snap, &mut self.interaction, is_demo, now);
                    } else {
                        draw_compact_diagram(ui, snap, &mut self.interaction, is_demo, now);
                    }
                } else if is_connecting {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label("Connecting to Logitech G300 / G300s...");
                        });
                    });
                } else if let Some(err) = &self.error {
                    open_demo = draw_empty_error_state(ui, err);
                }
            });

        if open_demo {
            self.enter_demo(Mode::F3);
        }
    }

    /// Render one full UI frame (shared by `eframe::App::ui` and headless tests).
    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        let now = Instant::now();
        self.drain_monitor_events(now);
        self.sync_window_title(ui.ctx());

        // Panels first, CentralPanel last (egui 0.36).
        self.draw_header(ui);
        self.draw_bottom_bar(ui);
        self.draw_central(ui, now);

        self.interaction
            .expire_pulses_and_schedule_repaint(ui.ctx(), now);
    }
}

impl eframe::App for GspartaApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        if self.drain_monitor_events(now) {
            self.sync_window_title(ctx);
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }
}

fn draw_mode_badge(ui: &mut egui::Ui, mode: Mode) {
    let selection = ui.visuals().selection;
    egui::Frame::new()
        .fill(selection.bg_fill)
        .stroke(selection.stroke)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("Mode {mode}"))
                    .heading()
                    .strong()
                    .color(selection.stroke.color),
            );
        });
}

fn draw_tag_pill(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small());
        });
}

fn draw_live_status_badge(ui: &mut egui::Ui, state: LiveConnection) {
    match state {
        LiveConnection::Connected => {
            let dot_color = if ui.visuals().dark_mode {
                Color32::from_rgb(64, 210, 114)
            } else {
                Color32::from_rgb(24, 148, 68)
            };
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(9, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 4.0, dot_color);
                        ui.label(RichText::new("Live").small().strong());
                    });
                });
        }
        LiveConnection::Connecting => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.spinner();
                ui.label(
                    RichText::new("Connecting...")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            });
        }
        LiveConnection::Disconnected => {
            let border = ui.visuals().error_fg_color;
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(9, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                        ui.painter()
                            .circle_stroke(rect.center(), 3.8, Stroke::new(1.5, border));
                        ui.label(RichText::new("Disconnected").small().color(border));
                    });
                });
        }
    }
}

fn draw_led_indicator(ui: &mut egui::Ui, colour: Option<Colour>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
        let center = rect.center();
        let radius = 5.5;
        let border = ui.visuals().widgets.noninteractive.fg_stroke;

        match colour {
            Some(Colour::Black) | None => {
                ui.painter().circle_stroke(center, radius, border);
            }
            Some(c) => {
                let fill = led_preview_color(c);
                ui.painter().circle(center, radius, fill, border);
            }
        }

        let label = match colour {
            Some(Colour::Black) => "LED: Black (Off)".to_owned(),
            Some(c) => format!("LED: {}", capitalize_colour(c)),
            None => "LED: Unknown".to_owned(),
        };
        ui.label(label);
    });
}

fn draw_dpi_summary(ui: &mut egui::Ui, cfg: &ModeConfig, active_dpi_slot: usize) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new("DPI:").strong());

        for slot in 0..4 {
            if let Ok((dpi, is_default)) = cfg.dpi(slot) {
                let is_active = slot == active_dpi_slot;
                if is_active {
                    let tag = if is_default {
                        "Active, Default"
                    } else {
                        "Active"
                    };
                    let selection = ui.visuals().selection;
                    egui::Frame::new()
                        .fill(selection.bg_fill)
                        .stroke(selection.stroke)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("#{}: {dpi} ({tag})", slot + 1))
                                    .monospace()
                                    .color(selection.stroke.color),
                            );
                        });
                } else if is_default {
                    ui.label(RichText::new(format!("#{}: {dpi} (Default)", slot + 1)).monospace());
                } else {
                    ui.label(RichText::new(format!("#{}: {dpi}", slot + 1)).monospace());
                }
            }
        }

        ui.separator();
        let (shift_dpi, shift_enabled) = cfg.dpi_shift_raw();
        let shift_text = if shift_enabled {
            format!("DPI Shift: {shift_dpi}")
        } else {
            format!("DPI Shift: Off ({shift_dpi})")
        };
        ui.label(RichText::new(shift_text).monospace());
    });
}

fn draw_inline_error_banner(ui: &mut egui::Ui, err: &ReadError) {
    let err_color = ui.visuals().error_fg_color;
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(Stroke::new(1.0, err_color))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&err.title).strong().color(err_color));
                ui.label("—");
                ui.label(&err.hint);
            });
        });
}

fn draw_empty_error_state(ui: &mut egui::Ui, err: &ReadError) -> bool {
    let mut open_demo = false;
    let err_color = ui.visuals().error_fg_color;

    ui.vertical_centered(|ui| {
        let top_pad = ((ui.available_height() - 200.0) * 0.35).max(16.0);
        ui.add_space(top_pad);

        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.set_max_width(460.0);
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                    ui.label(RichText::new(&err.title).heading().color(err_color));
                    ui.add_space(6.0);
                    ui.label(&err.detail);
                    ui.add_space(6.0);
                    ui.label(RichText::new(&err.hint).color(ui.visuals().weak_text_color()));
                    ui.add_space(14.0);

                    ui.horizontal(|ui| {
                        let selection = ui.visuals().selection;
                        let demo_btn = egui::Button::new(
                            RichText::new("Open Demo Preview").color(selection.stroke.color),
                        )
                        .fill(selection.bg_fill);
                        if ui.add(demo_btn).clicked() {
                            open_demo = true;
                        }
                    });
                });
            });
    });

    open_demo
}

fn capitalize_colour(colour: Colour) -> &'static str {
    match colour {
        Colour::Black => "Black",
        Colour::Red => "Red",
        Colour::Green => "Green",
        Colour::Yellow => "Yellow",
        Colour::Blue => "Blue",
        Colour::Magenta => "Magenta",
        Colour::Cyan => "Cyan",
        Colour::White => "White",
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui::{Pos2, Rect};

    use crate::error::Error;
    use crate::gui::diagram::PULSE_DURATION;
    use crate::gui::matcher::PhysicalButtons;
    use crate::protocol::DeviceStatus;

    use super::*;

    fn run_frames(
        ctx: &egui::Context,
        app: &mut GspartaApp,
        size: Vec2,
        frames: usize,
    ) -> egui::FullOutput {
        let mut last = None;
        for _ in 0..frames {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.render_ui(ui));
            out.textures_delta.clear();
            last = Some(out);
        }
        last.expect("at least one frame")
    }

    #[test]
    fn renders_wide_compact_and_zoomed_in_dark_and_light_themes_without_idle_repaints() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            let mut app = GspartaApp::for_tests(&ctx, Ok(demo_snapshot(Mode::F3)));
            ctx.set_theme(theme);

            let wide_out = run_frames(&ctx, &mut app, Vec2::new(960.0, 680.0), 3);
            assert!(
                !wide_out.shapes.is_empty(),
                "wide layout should emit shapes"
            );
            let delay = wide_out
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map_or(Duration::ZERO, |v| v.repaint_delay);
            assert_eq!(
                delay,
                Duration::MAX,
                "idle demo UI should not request continuous repaints"
            );

            ctx.set_zoom_factor(1.5);
            let compact_out = run_frames(&ctx, &mut app, Vec2::new(520.0, 420.0), 2);
            assert!(!compact_out.shapes.is_empty());
        }
    }

    #[test]
    fn renders_disconnected_error_state_without_continuous_repaints() {
        let ctx = egui::Context::default();
        let err = ReadError::from_error(&Error::DeviceNotFound);
        let mut app = GspartaApp::for_tests(&ctx, Err(err));

        let out = run_frames(&ctx, &mut app, Vec2::new(960.0, 680.0), 3);
        assert!(!out.shapes.is_empty());
        let delay = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(Duration::ZERO, |v| v.repaint_delay);
        assert_eq!(
            delay,
            Duration::MAX,
            "disconnected state should not spin CPU with continuous repaints"
        );
    }

    #[test]
    fn hovering_button_card_text_uses_pointing_hand_not_text_cursor() {
        let ctx = egui::Context::default();
        let mut app = GspartaApp::for_tests(&ctx, Ok(demo_snapshot(Mode::F3)));
        let size = Vec2::new(960.0, 680.0);

        let _ = run_frames(&ctx, &mut app, size, 2);

        let card_pos = Pos2::new(150.0, 165.0);
        let mut out = None;
        for _ in 0..2 {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(card_pos));
            let mut frame = ctx.run_ui(input, |ui| app.render_ui(ui));
            frame.textures_delta.clear();
            out = Some(frame);
        }
        let out = out.expect("frame output");
        assert_ne!(
            out.platform_output.cursor_icon,
            egui::CursorIcon::Text,
            "hovering a button card must not show the text-selection cursor"
        );
        assert_eq!(
            out.platform_output.cursor_icon,
            egui::CursorIcon::PointingHand
        );
        assert_eq!(app.interaction.hovered_button(), Some(1));
    }

    #[test]
    fn monitor_events_update_active_mode_dpi_and_button_flash() {
        let ctx = egui::Context::default();
        let mut app = GspartaApp::for_tests(
            &ctx,
            Ok(ActiveProfileSnapshot::new(
                Mode::F3,
                ModeConfig::factory_default(Mode::F3),
                1,
                DataSource::Hardware,
            )),
        );
        let now = Instant::now();

        app.apply_monitor_event(
            MonitorEvent::Synced {
                status: DeviceStatus {
                    mode: Mode::F3,
                    active_dpi_slot: 1,
                },
                configs: [
                    ModeConfig::factory_default(Mode::F3),
                    ModeConfig::factory_default(Mode::F4),
                    ModeConfig::factory_default(Mode::F5),
                ],
                has_mouse_stream: true,
            },
            now,
        );
        assert_eq!(app.snapshot.as_ref().unwrap().mode, Mode::F3);

        app.apply_monitor_event(
            MonitorEvent::StatusChanged {
                status: DeviceStatus {
                    mode: Mode::F4,
                    active_dpi_slot: 2,
                },
                pulsed: PhysicalButtons::from_button(8),
            },
            now,
        );
        let snap = app.snapshot.as_ref().unwrap();
        assert_eq!(snap.mode, Mode::F4);
        assert_eq!(snap.active_dpi_slot, 2);
        assert!(app.interaction.press_intensity(8, now) > 0.9);
        assert_eq!(
            app.interaction.press_intensity(8, now + PULSE_DURATION),
            0.0
        );

        app.apply_monitor_event(
            MonitorEvent::ButtonsChanged {
                held: PhysicalButtons::from_button(1),
                pulsed: PhysicalButtons::from_button(1),
            },
            now,
        );
        assert_eq!(
            app.interaction.press_intensity(1, now + PULSE_DURATION),
            1.0
        );
        let out = run_frames(&ctx, &mut app, Vec2::new(960.0, 680.0), 2);
        assert!(!out.shapes.is_empty());
    }

    #[test]
    fn embedded_svg_asset_loads_via_svg_loader() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let uri = "bytes://assets/logitech_g300s_outline.svg";
        let bytes = include_bytes!("../../assets/logitech_g300s_outline.svg");
        ctx.include_bytes(uri, bytes.as_slice());

        let poll = ctx
            .try_load_image(uri, egui::SizeHint::Width(320))
            .expect("SVG asset must decode cleanly with resvg");
        assert!(matches!(poll, egui::load::ImagePoll::Ready { .. }));
    }
}
