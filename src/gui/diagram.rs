use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Id, Layout, Pos2, Rect, RichText, Sense, Shape,
    Stroke, StrokeKind, TextStyle, Vec2, WidgetInfo, WidgetType,
};

use crate::gui::layout::{
    BUTTON_HOTSPOTS, ButtonHotspot, CalloutSide, LEFT_COLUMN_BUTTONS, LEFT_LED_STRIP_SVG,
    RIGHT_COLUMN_BUTTONS, RIGHT_LED_STRIP_SVG, SVG_ASPECT_RATIO, hotspot, project_svg_point,
};
use crate::gui::matcher::PhysicalButtons;
use crate::gui::reader::ActiveProfileSnapshot;
use crate::protocol::Colour;

pub const PULSE_DURATION: Duration = Duration::from_millis(260);
const PULSE_FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// Interactive UI & live button-press state separated from profile data so the diagram
/// can borrow `&ActiveProfileSnapshot` without cloning per frame.
#[derive(Default)]
pub struct InteractionState {
    selected_button: Option<u8>,
    hovered_button: Option<u8>,
    held_buttons: PhysicalButtons,
    pulse_until: [Option<Instant>; 9],
}

impl InteractionState {
    #[must_use]
    pub const fn active_button(&self) -> Option<u8> {
        match self.hovered_button {
            Some(b) => Some(b),
            None => self.selected_button,
        }
    }

    #[cfg(test)]
    #[must_use]
    pub const fn hovered_button(&self) -> Option<u8> {
        self.hovered_button
    }

    pub fn set_held(&mut self, held: PhysicalButtons) {
        self.held_buttons = held;
    }

    pub fn clear_hardware_presses(&mut self) {
        self.held_buttons = PhysicalButtons::EMPTY;
    }

    pub fn clear_all_presses(&mut self) {
        self.held_buttons = PhysicalButtons::EMPTY;
        self.pulse_until = [None; 9];
    }

    pub fn trigger_pulse(&mut self, buttons: PhysicalButtons, now: Instant) {
        if buttons.is_empty() {
            return;
        }
        let expiry = now + PULSE_DURATION;
        for button in buttons.iter() {
            self.pulse_until[(button - 1) as usize] = Some(expiry);
        }
    }

    #[must_use]
    pub fn press_intensity(&self, button: u8, now: Instant) -> f32 {
        if self.held_buttons.contains(button) {
            return 1.0;
        }
        if let Some(until) = self.pulse_until[(button - 1) as usize]
            && until > now
        {
            let remaining = until.saturating_duration_since(now).as_secs_f32();
            return (remaining / PULSE_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        }
        0.0
    }

    pub fn expire_pulses_and_schedule_repaint(&mut self, ctx: &egui::Context, now: Instant) {
        let mut any_active_pulse = false;
        for slot in &mut self.pulse_until {
            if let Some(until) = *slot {
                if until <= now {
                    *slot = None;
                } else {
                    any_active_pulse = true;
                }
            }
        }
        if any_active_pulse {
            ctx.request_repaint_after(PULSE_FRAME_INTERVAL);
        }
    }
}

/// Draw the 3-column desktop diagram (left callouts | mouse SVG | right callouts) with leader lines.
pub fn draw_wide_diagram(
    ui: &mut egui::Ui,
    snapshot: &ActiveProfileSnapshot,
    interaction: &mut InteractionState,
    demo_mode: bool,
    now: Instant,
) {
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

    let _ = ui.allocate_rect(avail_rect, Sense::hover());

    paint_mouse_svg(ui, image_rect, snapshot.config.colour());

    let mut frame_outcome = FrameInteraction::new(interaction.selected_button);
    let mut card_ports: [Option<Pos2>; 9] = [None; 9];

    let card_h = 56.0_f32.min(((avail_rect.height() - 48.0) / 5.0).max(46.0));
    let card_spacing = 10.0_f32;
    let active_btn = interaction.active_button();

    for (buttons, col_x, align, port_side) in [
        (
            LEFT_COLUMN_BUTTONS.as_slice(),
            left_col_x,
            Align::RIGHT,
            CalloutSide::Left,
        ),
        (
            RIGHT_COLUMN_BUTTONS.as_slice(),
            right_col_x,
            Align::LEFT,
            CalloutSide::Right,
        ),
    ] {
        let ys = compute_column_ys(buttons, image_rect, avail_rect, card_h, card_spacing);
        for (&button, top_y) in buttons.iter().zip(ys) {
            let h = hotspot(button);
            let card_rect = Rect::from_min_size(Pos2::new(col_x, top_y), Vec2::new(col_w, card_h));
            let binding = snapshot.binding_label(button);
            let highlighted = active_btn == Some(button);
            let press = interaction.press_intensity(button, now);
            let resp = draw_button_card(ui, card_rect, h, binding, highlighted, press, align);
            frame_outcome.record(button, &resp, demo_mode);

            let port_x = match port_side {
                CalloutSide::Left => card_rect.right(),
                CalloutSide::Right => card_rect.left(),
            };
            card_ports[(button - 1) as usize] = Some(Pos2::new(port_x, card_rect.center().y));
        }
    }

    // Paint leader lines in z-order: idle -> hover/selected -> pressed/flashing.
    let painter = ui.painter();
    for pass in 0..3u8 {
        for h in &BUTTON_HOTSPOTS {
            let press = interaction.press_intensity(h.button, now);
            let is_hi = active_btn == Some(h.button);
            let layer = if press > 0.0 {
                2
            } else if is_hi {
                1
            } else {
                0
            };
            if layer != pass {
                continue;
            }
            if let Some(card_port) = card_ports[(h.button - 1) as usize] {
                paint_leader_line(
                    painter,
                    ui.visuals(),
                    h,
                    image_rect,
                    card_port,
                    is_hi,
                    press,
                );
            }
        }
    }

    for h in &BUTTON_HOTSPOTS {
        let binding = snapshot.binding_label(h.button);
        let is_hi = active_btn == Some(h.button);
        let press = interaction.press_intensity(h.button, now);
        let resp = draw_anchor_marker(ui, h, image_rect, binding, is_hi, press);
        frame_outcome.record(h.button, &resp, demo_mode);
    }

    frame_outcome.apply(interaction, now);
}

/// Draw the compact scrollable diagram for narrow windows or high zoom levels.
pub fn draw_compact_diagram(
    ui: &mut egui::Ui,
    snapshot: &ActiveProfileSnapshot,
    interaction: &mut InteractionState,
    demo_mode: bool,
    now: Instant,
) {
    let mut frame_outcome = FrameInteraction::new(interaction.selected_button);
    let active_btn = interaction.active_button();

    egui::ScrollArea::vertical()
        .id_salt("compact_diagram_scroll")
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let img_h = (avail_w * 0.85).clamp(240.0, 340.0);
            let img_w = img_h * SVG_ASPECT_RATIO;

            ui.vertical_centered(|ui| {
                let (image_rect, _) =
                    ui.allocate_exact_size(Vec2::new(img_w, img_h), Sense::hover());
                paint_mouse_svg(ui, image_rect, snapshot.config.colour());

                for h in &BUTTON_HOTSPOTS {
                    let binding = snapshot.binding_label(h.button);
                    let is_hi = active_btn == Some(h.button);
                    let press = interaction.press_intensity(h.button, now);
                    let resp = draw_anchor_marker(ui, h, image_rect, binding, is_hi, press);
                    frame_outcome.record(h.button, &resp, demo_mode);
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
                        let binding = snapshot.binding_label(h.button);
                        let is_hi = active_btn == Some(h.button);
                        let press = interaction.press_intensity(h.button, now);
                        let resp =
                            draw_button_card(ui, rect, h, binding, is_hi, press, Align::LEFT);
                        frame_outcome.record(h.button, &resp, demo_mode);
                    }
                });
                ui.add_space(6.0);
            }
        });

    frame_outcome.apply(interaction, now);
}

/// Preview RGB swatch colour for a Logitech G300s hardware LED colour.
#[must_use]
pub const fn led_preview_color(colour: Colour) -> Color32 {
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

struct FrameInteraction {
    next_hover: Option<u8>,
    next_select: Option<u8>,
    demo_pulse: PhysicalButtons,
}

impl FrameInteraction {
    const fn new(current_select: Option<u8>) -> Self {
        Self {
            next_hover: None,
            next_select: current_select,
            demo_pulse: PhysicalButtons::EMPTY,
        }
    }

    fn record(&mut self, button: u8, resp: &egui::Response, demo_mode: bool) {
        if resp.hovered() {
            self.next_hover = Some(button);
        }
        if resp.clicked() {
            self.next_select = if self.next_select == Some(button) {
                None
            } else {
                Some(button)
            };
            if demo_mode {
                self.demo_pulse.insert(button);
            }
        }
    }

    fn apply(self, interaction: &mut InteractionState, now: Instant) {
        interaction.hovered_button = self.next_hover;
        interaction.selected_button = self.next_select;
        if !self.demo_pulse.is_empty() {
            interaction.trigger_pulse(self.demo_pulse, now);
        }
    }
}

fn paint_mouse_svg(ui: &mut egui::Ui, image_rect: Rect, colour: Option<Colour>) {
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

fn pressed_accent_colors(visuals: &egui::Visuals) -> (Color32, Color32) {
    let accent = visuals.warn_fg_color;
    let ink = if visuals.dark_mode {
        Color32::from_rgb(18, 18, 18)
    } else {
        Color32::WHITE
    };
    (accent, ink)
}

fn marker_badge_font(style: &egui::Style) -> FontId {
    let base = TextStyle::Monospace.resolve(style);
    FontId::new((base.size * 0.80).max(9.5), base.family)
}

fn draw_button_card(
    ui: &mut egui::Ui,
    rect: Rect,
    h: &ButtonHotspot,
    binding: &str,
    highlighted: bool,
    press_intensity: f32,
    align: Align,
) -> egui::Response {
    let id = Id::new(("button_card", h.button));
    let response = ui.interact(rect, id, Sense::click());
    let accessible_name = format!("{} ({}): {binding}", h.code, h.position_label);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &accessible_name));

    let pressed = press_intensity > 0.0;
    let active = highlighted || response.hovered() || response.has_focus();
    let (fill, stroke, weak_color, strong_color, press_accent) = {
        let visuals = ui.visuals();
        let (accent, _) = pressed_accent_colors(visuals);
        let fill = if pressed {
            accent.gamma_multiply(0.14 + 0.16 * press_intensity)
        } else if active {
            visuals.selection.bg_fill.gamma_multiply(0.35)
        } else {
            visuals.faint_bg_color
        };
        let stroke = if pressed {
            Stroke::new(2.2, accent)
        } else if active {
            visuals.selection.stroke
        } else {
            visuals.widgets.noninteractive.bg_stroke
        };
        (
            fill,
            stroke,
            visuals.weak_text_color(),
            visuals.strong_text_color(),
            accent,
        )
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        fill,
        stroke,
        StrokeKind::Inside,
    );

    if pressed {
        let dot_x = match align {
            Align::RIGHT => rect.left() + 12.0,
            _ => rect.right() - 12.0,
        };
        ui.painter()
            .circle_filled(Pos2::new(dot_x, rect.center().y), 3.8, press_accent);
    }

    let header_text = format!("{} · {}", h.code, h.position_label);
    let header_color = if pressed { press_accent } else { weak_color };

    let inner = rect.shrink2(Vec2::new(10.0, 6.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        ui.with_layout(Layout::top_down(align), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                egui::Label::new(RichText::new(header_text).small().color(header_color))
                    .selectable(false)
                    .sense(Sense::empty())
                    .truncate(),
            );
            let binding_color = if binding == "NONE" && !pressed {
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
    press_intensity: f32,
) {
    let anchor = h.project_anchor(image_rect);
    let stroke = if press_intensity > 0.0 {
        let (accent, _) = pressed_accent_colors(visuals);
        Stroke::new(2.0 + 1.2 * press_intensity, accent)
    } else if highlighted {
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
    press_intensity: f32,
) -> egui::Response {
    let center = h.project_anchor(image_rect);
    let hit_rect = Rect::from_center_size(center, Vec2::splat(24.0));
    let id = Id::new(("mouse_hotspot", h.button));
    let response = ui.interact(hit_rect, id, Sense::click());
    let label = format!("{} ({}): {binding}", h.code, h.position_label);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));

    let pressed = press_intensity > 0.0;
    let active = highlighted || response.hovered() || response.has_focus();
    let badge_font = marker_badge_font(ui.style());
    let visuals = ui.visuals();
    let painter = ui.painter();

    if pressed {
        let (accent, ink) = pressed_accent_colors(visuals);
        let halo_radius = 13.0 + 7.0 * (1.0 - press_intensity * 0.45);
        painter.circle_filled(
            center,
            halo_radius,
            accent.gamma_multiply(0.35 * press_intensity),
        );
        painter.circle(center, 12.5, accent, Stroke::new(2.0, visuals.panel_fill));
        painter.text(center, Align2::CENTER_CENTER, h.marker_tag, badge_font, ink);
    } else {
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
        painter.circle(center, radius, fill, stroke);
        painter.text(
            center,
            Align2::CENTER_CENTER,
            h.marker_tag,
            badge_font,
            text_color,
        );
    }

    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
