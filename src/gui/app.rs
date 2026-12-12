use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Key, KeyboardShortcut, Layout,
    Margin, Modifiers, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Vec2,
    ViewportCommand, WidgetInfo, WidgetType,
};

use crate::gui::layout::{
    BUTTON_HOTSPOTS, ButtonHotspot, CalloutSide, LEFT_COLUMN_BUTTONS, LEFT_LED_STRIP_SVG,
    RIGHT_COLUMN_BUTTONS, RIGHT_LED_STRIP_SVG, SVG_ASPECT_RATIO, hotspot, project_svg_point,
};
use crate::gui::reader::{
    ActiveProfileSnapshot, DataSource, HardwareReader, ReadError, demo_snapshot,
};
use crate::protocol::{Colour, Mode, ModeConfig, ReportRate};

const REFRESH_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::R);
const REFRESH_F5_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F5);

/// Read-only `egui` desktop inspector for Logitech G300 / G300s mice.
pub struct GspartaApp {
    snapshot: Option<ActiveProfileSnapshot>,
    error: Option<ReadError>,
    reader: HardwareReader,
    demo_mode: bool,
    demo_profile: Mode,
    selected_button: Option<u8>,
    hovered_button: Option<u8>,
    status_note: String,
    last_title: String,
}

impl GspartaApp {
    /// Construct the GUI app, installing SVG image loaders and typography once.
    pub fn new(cc: &eframe::CreationContext<'_>, demo_mode: bool, initial_mode: Mode) -> Self {
        Self::configure_context(&cc.egui_ctx);

        let mut app = Self {
            snapshot: None,
            error: None,
            reader: HardwareReader::default(),
            demo_mode,
            demo_profile: initial_mode,
            selected_button: None,
            hovered_button: None,
            status_note: String::new(),
            last_title: String::new(),
        };

        if demo_mode {
            app.load_demo(initial_mode);
        } else {
            app.trigger_refresh(&cc.egui_ctx);
        }

        app
    }

    /// Construct an isolated instance for headless UI tests without accessing USB hardware.
    #[cfg(test)]
    pub fn for_tests(
        ctx: &egui::Context,
        initial: Result<ActiveProfileSnapshot, ReadError>,
    ) -> Self {
        Self::configure_context(ctx);
        match initial {
            Ok(snap) => {
                let demo_mode = snap.source == DataSource::Demo;
                let demo_profile = snap.mode;
                let status_note = match snap.source {
                    DataSource::Hardware => {
                        "Read-only snapshot from Logitech G300 / G300s".to_owned()
                    }
                    DataSource::Demo => "Demo preview (stock factory defaults)".to_owned(),
                };
                Self {
                    snapshot: Some(snap),
                    error: None,
                    reader: HardwareReader::default(),
                    demo_mode,
                    demo_profile,
                    selected_button: None,
                    hovered_button: None,
                    status_note,
                    last_title: String::new(),
                }
            }
            Err(err) => Self {
                snapshot: None,
                error: Some(err),
                reader: HardwareReader::default(),
                demo_mode: false,
                demo_profile: Mode::F3,
                selected_button: None,
                hovered_button: None,
                status_note: "Hardware read failed".to_owned(),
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

    fn load_demo(&mut self, mode: Mode) {
        self.demo_mode = true;
        self.demo_profile = mode;
        self.error = None;
        self.snapshot = Some(demo_snapshot(mode));
        self.status_note = "Demo preview (stock factory defaults)".to_owned();
    }

    fn trigger_refresh(&mut self, ctx: &egui::Context) {
        self.demo_mode = false;
        self.status_note = "Reading active mode from Logitech G300/G300s...".to_owned();
        self.reader.start_read(ctx.clone());
    }

    fn sync_window_title(&mut self, ctx: &egui::Context) {
        let title = match &self.snapshot {
            Some(snap) if snap.source == DataSource::Demo => {
                format!("gsparta — Mode {} (Demo)", snap.mode)
            }
            Some(snap) => format!("gsparta — Mode {}", snap.mode),
            None => "gsparta — Logitech G300 / G300s".to_owned(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn active_button(&self) -> Option<u8> {
        self.hovered_button.or(self.selected_button)
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let mut request_refresh = false;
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

                        if self.demo_mode {
                            for mode in Mode::ALL {
                                let selected = self.demo_profile == mode;
                                if ui.selectable_label(selected, mode.to_string()).clicked()
                                    && !selected
                                {
                                    switch_demo_mode = Some(mode);
                                }
                            }
                            ui.separator();
                            if ui.button("Read Mouse").clicked() {
                                request_refresh = true;
                            }
                        } else {
                            if self.reader.is_loading() {
                                ui.spinner();
                            }
                            let selection = ui.visuals().selection;
                            let shortcut = ui.ctx().format_shortcut(&REFRESH_SHORTCUT);
                            let refresh_btn = egui::Button::new(
                                RichText::new("Refresh").color(selection.stroke.color),
                            )
                            .fill(selection.bg_fill)
                            .shortcut_text(shortcut);

                            let resp = ui
                                .add_enabled(!self.reader.is_loading(), refresh_btn)
                                .on_disabled_hover_text("Reading active mode from mouse");
                            if resp.clicked() {
                                request_refresh = true;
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
            self.load_demo(mode);
        }
        if request_refresh {
            self.trigger_refresh(ui.ctx());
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

    fn draw_central(&mut self, ui: &mut egui::Ui) {
        let mut action = CentralAction::None;

        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(16, 12)))
            .show(ui, |ui| {
                if let Some(snap) = self.snapshot.clone() {
                    if let Some(err) = &self.error {
                        draw_inline_error_banner(ui, err);
                        ui.add_space(8.0);
                    }

                    let avail = ui.available_size();
                    if avail.x >= 700.0 && avail.y >= 390.0 {
                        self.draw_wide_diagram(ui, &snap.config);
                    } else {
                        self.draw_compact_diagram(ui, &snap.config);
                    }
                } else if self.reader.is_loading() {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label("Reading active mode from Logitech G300 / G300s...");
                        });
                    });
                } else if let Some(err) = self.error.clone() {
                    action = draw_empty_error_state(ui, &err);
                }
            });

        match action {
            CentralAction::None => {}
            CentralAction::Retry => self.trigger_refresh(ui.ctx()),
            CentralAction::OpenDemo => self.load_demo(self.demo_profile),
        }
    }

    fn draw_wide_diagram(&mut self, ui: &mut egui::Ui, cfg: &ModeConfig) {
        let avail_rect = ui.available_rect_before_wrap();
        let col_w = (avail_rect.width() * 0.28).clamp(205.0, 270.0);
        let gap = (avail_rect.width() * 0.04).clamp(22.0, 44.0);
        let center_max_w = (avail_rect.width() - 2.0 * col_w - 2.0 * gap).max(160.0);
        let center_max_h = (avail_rect.height() - 8.0).max(260.0);

        let img_h = center_max_h.min(center_max_w / SVG_ASPECT_RATIO);
        let img_w = img_h * SVG_ASPECT_RATIO;

        let total_w = 2.0 * col_w + 2.0 * gap + img_w;
        let origin_x = avail_rect.center().x - total_w * 0.5;
        let image_rect = Rect::from_min_size(
            Pos2::new(origin_x + col_w + gap, avail_rect.center().y - img_h * 0.5),
            Vec2::new(img_w, img_h),
        );

        let left_col_x = origin_x;
        let right_col_x = image_rect.right() + gap;

        // Reserve the diagram region so CentralPanel accounts for its space.
        let _ = ui.allocate_rect(avail_rect, Sense::hover());

        // 1. Paint the G300s SVG outline and LED side accents.
        paint_mouse_svg(ui, image_rect, cfg.colour());

        // 2. Layout Left (4) and Right (5) callout cards cleanly without overlap.
        let mut next_hover = None;
        let mut next_select = self.selected_button;
        let mut card_ports: [Option<Pos2>; 9] = [None; 9];

        let card_h = 56.0_f32.min(((avail_rect.height() - 48.0) / 5.0).max(46.0));
        let card_spacing = 10.0_f32;

        let left_positions = compute_column_ys(
            &LEFT_COLUMN_BUTTONS,
            image_rect,
            avail_rect,
            card_h,
            card_spacing,
        );
        let right_positions = compute_column_ys(
            &RIGHT_COLUMN_BUTTONS,
            image_rect,
            avail_rect,
            card_h,
            card_spacing,
        );

        let active_btn = self.active_button();

        for (&button, top_y) in LEFT_COLUMN_BUTTONS.iter().zip(left_positions) {
            let h = hotspot(button);
            let card_rect =
                Rect::from_min_size(Pos2::new(left_col_x, top_y), Vec2::new(col_w, card_h));
            let binding = format_binding(cfg, button);
            let highlighted = active_btn == Some(button);
            let resp = draw_button_card(ui, card_rect, h, &binding, highlighted, Align::RIGHT);
            if resp.hovered() {
                next_hover = Some(button);
            }
            if resp.clicked() {
                next_select = toggle_selection(next_select, button);
            }
            card_ports[(button - 1) as usize] =
                Some(Pos2::new(card_rect.right(), card_rect.center().y));
        }

        for (&button, top_y) in RIGHT_COLUMN_BUTTONS.iter().zip(right_positions) {
            let h = hotspot(button);
            let card_rect =
                Rect::from_min_size(Pos2::new(right_col_x, top_y), Vec2::new(col_w, card_h));
            let binding = format_binding(cfg, button);
            let highlighted = active_btn == Some(button);
            let resp = draw_button_card(ui, card_rect, h, &binding, highlighted, Align::LEFT);
            if resp.hovered() {
                next_hover = Some(button);
            }
            if resp.clicked() {
                next_select = toggle_selection(next_select, button);
            }
            card_ports[(button - 1) as usize] =
                Some(Pos2::new(card_rect.left(), card_rect.center().y));
        }

        // 3. Paint leader lines first (muted beneath, highlighted on top), then interactive markers.
        let painter = ui.painter();
        for pass_highlighted in [false, true] {
            for h in &BUTTON_HOTSPOTS {
                let is_hi = active_btn == Some(h.button);
                if is_hi != pass_highlighted {
                    continue;
                }
                if let Some(card_port) = card_ports[(h.button - 1) as usize] {
                    paint_leader_line(painter, ui.visuals(), h, image_rect, card_port, is_hi);
                }
            }
        }

        // 4. Interactive, keyboard-focusable anchor markers over the mouse SVG.
        for h in &BUTTON_HOTSPOTS {
            let binding = format_binding(cfg, h.button);
            let is_hi = active_btn == Some(h.button);
            let resp = draw_anchor_marker(ui, h, image_rect, &binding, is_hi);
            if resp.hovered() {
                next_hover = Some(h.button);
            }
            if resp.clicked() {
                next_select = toggle_selection(next_select, h.button);
            }
        }

        self.hovered_button = next_hover;
        self.selected_button = next_select;
    }

    fn draw_compact_diagram(&mut self, ui: &mut egui::Ui, cfg: &ModeConfig) {
        let mut next_hover = None;
        let mut next_select = self.selected_button;
        let active_btn = self.active_button();

        egui::ScrollArea::vertical()
            .id_salt("compact_diagram_scroll")
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let img_h = (avail_w * 0.85).clamp(240.0, 340.0);
                let img_w = img_h * SVG_ASPECT_RATIO;

                ui.vertical_centered(|ui| {
                    let (image_rect, _) =
                        ui.allocate_exact_size(Vec2::new(img_w, img_h), Sense::hover());
                    paint_mouse_svg(ui, image_rect, cfg.colour());

                    for h in &BUTTON_HOTSPOTS {
                        let binding = format_binding(cfg, h.button);
                        let is_hi = active_btn == Some(h.button);
                        let resp = draw_anchor_marker(ui, h, image_rect, &binding, is_hi);
                        if resp.hovered() {
                            next_hover = Some(h.button);
                        }
                        if resp.clicked() {
                            next_select = toggle_selection(next_select, h.button);
                        }
                    }
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                let cols = if avail_w >= 460.0 { 2 } else { 1 };
                let spacing = 8.0;
                let card_w = ((avail_w - spacing * (cols - 1) as f32) / cols as f32).max(180.0);
                let card_h = 54.0;

                for chunk in BUTTON_HOTSPOTS.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        for h in chunk {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
                            let binding = format_binding(cfg, h.button);
                            let is_hi = active_btn == Some(h.button);
                            let resp = draw_button_card(ui, rect, h, &binding, is_hi, Align::LEFT);
                            if resp.hovered() {
                                next_hover = Some(h.button);
                            }
                            if resp.clicked() {
                                next_select = toggle_selection(next_select, h.button);
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            });

        self.hovered_button = next_hover;
        self.selected_button = next_select;
    }
    /// Render one full UI frame (shared by `eframe::App::ui` and headless tests).
    pub fn render_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(outcome) = self.reader.poll() {
            match outcome {
                Ok(snap) => {
                    self.status_note = "Read-only snapshot from Logitech G300 / G300s".to_owned();
                    self.error = None;
                    self.snapshot = Some(snap);
                }
                Err(err) => {
                    self.status_note = "Hardware read failed".to_owned();
                    self.error = Some(err);
                }
            }
        }

        if !self.demo_mode
            && !self.reader.is_loading()
            && ui.input_mut(|i| {
                i.consume_shortcut(&REFRESH_SHORTCUT) || i.consume_shortcut(&REFRESH_F5_SHORTCUT)
            })
        {
            self.trigger_refresh(ui.ctx());
        }

        self.sync_window_title(ui.ctx());

        // Panels first, CentralPanel last (egui 0.36).
        self.draw_header(ui);
        self.draw_bottom_bar(ui);
        self.draw_central(ui);
    }
}

impl eframe::App for GspartaApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }
}

enum CentralAction {
    None,
    Retry,
    OpenDemo,
}

fn toggle_selection(current: Option<u8>, button: u8) -> Option<u8> {
    if current == Some(button) {
        None
    } else {
        Some(button)
    }
}

fn format_binding(cfg: &ModeConfig, button: u8) -> String {
    let text = cfg.format_button(button).unwrap_or_default();
    if text.is_empty() {
        "NONE".to_owned()
    } else {
        text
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

fn draw_empty_error_state(ui: &mut egui::Ui, err: &ReadError) -> CentralAction {
    let mut action = CentralAction::None;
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
                        let retry_btn =
                            egui::Button::new(RichText::new("Retry").color(selection.stroke.color))
                                .fill(selection.bg_fill);
                        if ui.add(retry_btn).clicked() {
                            action = CentralAction::Retry;
                        }

                        if ui.button("Open Demo Preview").clicked() {
                            action = CentralAction::OpenDemo;
                        }
                    });
                });
            });
    });

    action
}

fn paint_mouse_svg(ui: &mut egui::Ui, image_rect: Rect, colour: Option<Colour>) {
    // Paint subtle side LED accent curves behind the outline when LED is enabled.
    if let Some(c) = colour
        && c != Colour::Black
    {
        let led_color = led_preview_color(c);
        let glow_color = led_color.gamma_multiply(0.28);
        let core_color = led_color.gamma_multiply(0.85);
        let painter = ui.painter();
        for strip in [LEFT_LED_STRIP_SVG, RIGHT_LED_STRIP_SVG] {
            let pts: Vec<Pos2> = strip
                .iter()
                .map(|&xy| project_svg_point(xy, image_rect))
                .collect();
            painter.add(Shape::line(pts.clone(), Stroke::new(10.0, glow_color)));
            painter.add(Shape::line(pts, Stroke::new(3.0, core_color)));
        }
    }

    let outline_tint = ui.visuals().text_color();
    let image = egui::Image::new(egui::include_image!(
        "../../assets/logitech_g300s_outline.svg"
    ))
    .fit_to_exact_size(image_rect.size())
    .tint(outline_tint);
    let _ = ui.put(image_rect, image);
}

fn compute_column_ys(
    buttons: &[u8],
    image_rect: Rect,
    avail_rect: Rect,
    card_h: f32,
    spacing: f32,
) -> Vec<f32> {
    let count = buttons.len();
    let mut ys: Vec<f32> = buttons
        .iter()
        .map(|&b| {
            let h = hotspot(b);
            let target_y = h
                .project_elbow(image_rect)
                .unwrap_or_else(|| h.project_anchor(image_rect))
                .y;
            target_y - card_h * 0.5
        })
        .collect();

    let min_top = avail_rect.top() + 4.0;
    let max_bottom = avail_rect.bottom() - 4.0;

    // Forward pass: push overlapping cards downward.
    for i in 0..count {
        if i == 0 {
            ys[i] = ys[i].max(min_top);
        } else {
            let min_y = ys[i - 1] + card_h + spacing;
            if ys[i] < min_y {
                ys[i] = min_y;
            }
        }
    }

    // Backward pass: keep the bottom card inside avail_rect.
    if let Some(last) = ys.last_mut() {
        let max_last_top = (max_bottom - card_h).max(min_top);
        if *last > max_last_top {
            *last = max_last_top;
        }
    }
    for i in (0..count.saturating_sub(1)).rev() {
        let max_y = ys[i + 1] - card_h - spacing;
        if ys[i] > max_y {
            ys[i] = max_y;
        }
    }

    ys
}

fn draw_button_card(
    ui: &mut egui::Ui,
    rect: Rect,
    h: &ButtonHotspot,
    binding: &str,
    highlighted: bool,
    align: Align,
) -> egui::Response {
    let id = Id::new(("button_card", h.button));
    let response = ui.interact(rect, id, Sense::click());
    let accessible_name = format!("{} ({}): {binding}", h.code, h.position_label);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &accessible_name));

    let active = highlighted || response.hovered() || response.has_focus();
    let (fill, stroke, weak_color, strong_color) = {
        let visuals = ui.visuals();
        let fill = if active {
            visuals.selection.bg_fill.gamma_multiply(0.35)
        } else {
            visuals.faint_bg_color
        };
        let stroke = if active {
            visuals.selection.stroke
        } else {
            visuals.widgets.noninteractive.bg_stroke
        };
        (
            fill,
            stroke,
            visuals.weak_text_color(),
            visuals.strong_text_color(),
        )
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        fill,
        stroke,
        StrokeKind::Inside,
    );

    let inner = rect.shrink2(Vec2::new(10.0, 6.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        ui.with_layout(Layout::top_down(align), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{} · {}", h.code, h.position_label))
                        .small()
                        .color(weak_color),
                )
                .selectable(false)
                .sense(Sense::empty())
                .truncate(),
            );
            let binding_color = if binding == "NONE" {
                weak_color
            } else {
                strong_color
            };
            ui.add(
                egui::Label::new(
                    RichText::new(binding)
                        .monospace()
                        .strong()
                        .color(binding_color),
                )
                .selectable(false)
                .sense(Sense::empty())
                .truncate(),
            );
        });
    });

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_leader_line(
    painter: &egui::Painter,
    visuals: &egui::Visuals,
    h: &ButtonHotspot,
    image_rect: Rect,
    card_port: Pos2,
    highlighted: bool,
) {
    let anchor = h.project_anchor(image_rect);
    let stroke = if highlighted {
        Stroke::new(2.2, visuals.selection.stroke.color)
    } else {
        Stroke::new(1.2, visuals.weak_text_color().gamma_multiply(0.75))
    };

    let stub_x = match h.side {
        CalloutSide::Left => (card_port.x + 12.0).min(anchor.x),
        CalloutSide::Right => (card_port.x - 12.0).max(anchor.x),
    };

    let mut points = Vec::with_capacity(4);
    points.push(anchor);
    if let Some(elbow) = h.project_elbow(image_rect) {
        points.push(elbow);
    }
    points.push(Pos2::new(stub_x, card_port.y));
    points.push(card_port);

    painter.add(Shape::line(points, stroke));
}

fn draw_anchor_marker(
    ui: &mut egui::Ui,
    h: &ButtonHotspot,
    image_rect: Rect,
    binding: &str,
    highlighted: bool,
) -> egui::Response {
    let center = h.project_anchor(image_rect);
    let hit_rect = Rect::from_center_size(center, Vec2::splat(24.0));
    let id = Id::new(("mouse_hotspot", h.button));
    let response = ui.interact(hit_rect, id, Sense::click());
    let label = format!("{} ({}): {binding}", h.code, h.position_label);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));

    let active = highlighted || response.hovered() || response.has_focus();
    let visuals = ui.visuals();
    let radius = if active { 12.0 } else { 10.0 };

    let (fill, stroke, text_color) = if active {
        (
            visuals.selection.bg_fill,
            Stroke::new(2.0, visuals.selection.stroke.color),
            visuals.selection.stroke.color,
        )
    } else {
        (
            visuals.panel_fill,
            Stroke::new(1.5, visuals.text_color()),
            visuals.strong_text_color(),
        )
    };

    let painter = ui.painter();
    painter.circle(center, radius, fill, stroke);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        h.marker_tag,
        FontId::new(10.5, FontFamily::Monospace),
        text_color,
    );

    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn led_preview_color(colour: Colour) -> Color32 {
    match colour {
        Colour::Black => Color32::TRANSPARENT,
        Colour::Red => Color32::from_rgb(225, 68, 68),
        Colour::Green => Color32::from_rgb(56, 198, 98),
        Colour::Yellow => Color32::from_rgb(235, 196, 46),
        Colour::Blue => Color32::from_rgb(66, 138, 245),
        Colour::Magenta => Color32::from_rgb(214, 78, 214),
        Colour::Cyan => Color32::from_rgb(46, 204, 214),
        Colour::White => Color32::from_rgb(240, 244, 248),
    }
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

    use crate::error::Error;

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
    fn wide_column_ys_stay_within_bounds_and_never_overlap() {
        let avail = Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 560.0));
        let img = Rect::from_min_size(Pos2::new(320.0, 10.0), Vec2::new(310.0, 540.0));
        let card_h = 56.0;
        let spacing = 10.0;

        for buttons in [
            LEFT_COLUMN_BUTTONS.as_slice(),
            RIGHT_COLUMN_BUTTONS.as_slice(),
        ] {
            let ys = compute_column_ys(buttons, img, avail, card_h, spacing);
            assert_eq!(ys.len(), buttons.len());
            for pair in ys.windows(2) {
                assert!(
                    pair[1] >= pair[0] + card_h + spacing - 0.01,
                    "cards overlapped: {ys:?}"
                );
            }
            assert!(ys[0] >= avail.top());
            assert!(*ys.last().unwrap() + card_h <= avail.bottom() + 0.01);
        }
    }

    #[test]
    fn renders_wide_compact_and_zoomed_in_dark_and_light_themes_without_idle_repaints() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            let mut app = GspartaApp::for_tests(&ctx, Ok(demo_snapshot(Mode::F3)));
            ctx.set_theme(theme);

            // Wide layout at default window size.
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

            // Compact layout at minimum window size and 150% zoom.
            ctx.set_zoom_factor(1.5);
            let compact_out = run_frames(&ctx, &mut app, Vec2::new(520.0, 420.0), 2);
            assert!(!compact_out.shapes.is_empty());
        }
    }

    #[test]
    fn renders_error_state_cleanly() {
        let ctx = egui::Context::default();
        let err = ReadError::from_error(&Error::DeviceNotFound);
        let mut app = GspartaApp::for_tests(&ctx, Err(err));

        let out = run_frames(&ctx, &mut app, Vec2::new(960.0, 680.0), 3);
        assert!(!out.shapes.is_empty());
        let delay = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(Duration::ZERO, |v| v.repaint_delay);
        assert_eq!(delay, Duration::MAX);
    }

    #[test]
    fn hovering_button_card_text_uses_pointing_hand_not_text_cursor() {
        let ctx = egui::Context::default();
        let mut app = GspartaApp::for_tests(&ctx, Ok(demo_snapshot(Mode::F3)));
        let size = Vec2::new(960.0, 680.0);

        // Settle layout first.
        let _ = run_frames(&ctx, &mut app, size, 2);

        // Hover directly over the left-column Button1 card (including its text area).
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
        assert_eq!(app.hovered_button, Some(1));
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
