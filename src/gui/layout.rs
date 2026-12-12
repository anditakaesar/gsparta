use egui::{Pos2, Rect};

/// ViewBox width of `assets/logitech_g300s_outline.svg`.
pub const SVG_WIDTH: f32 = 950.0;
/// ViewBox height of `assets/logitech_g300s_outline.svg`.
pub const SVG_HEIGHT: f32 = 1655.0;
/// Aspect ratio (`width / height`) of the G300s outline SVG.
pub const SVG_ASPECT_RATIO: f32 = SVG_WIDTH / SVG_HEIGHT;

/// Side column where a button's callout card is placed in wide layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutSide {
    Left,
    Right,
}

/// Geometry and display metadata for one programmable G300/G300s button.
#[derive(Debug, Clone, Copy)]
pub struct ButtonHotspot {
    /// Hardware button index (`1..=9`).
    pub button: u8,
    /// Primary identifier (`Button1`..`Button3`, `G4`..`G9`).
    pub code: &'static str,
    /// Short badge text drawn on the mouse marker dot.
    pub marker_tag: &'static str,
    /// Physical location label for users.
    pub position_label: &'static str,
    /// Anchor coordinates `(x, y)` in SVG viewBox units (`0..950`, `0..1655`).
    pub svg_xy: [f32; 2],
    /// Side column for wide callout layout.
    pub side: CalloutSide,
    /// Optional intermediate SVG `(x, y)` knee point for non-crossing leader lines.
    pub elbow_svg_xy: Option<[f32; 2]>,
}

impl ButtonHotspot {
    /// Normalized anchor coordinates `(u, v)` in `[0.0, 1.0]`.
    #[must_use]
    pub const fn normalized_anchor(&self) -> [f32; 2] {
        [self.svg_xy[0] / SVG_WIDTH, self.svg_xy[1] / SVG_HEIGHT]
    }

    /// Project this button's SVG anchor into screen coordinates inside `image_rect`.
    #[must_use]
    pub fn project_anchor(&self, image_rect: Rect) -> Pos2 {
        project_svg_point(self.svg_xy, image_rect)
    }

    /// Project the optional leader-line elbow point into screen coordinates inside `image_rect`.
    #[must_use]
    pub fn project_elbow(&self, image_rect: Rect) -> Option<Pos2> {
        self.elbow_svg_xy
            .map(|xy| project_svg_point(xy, image_rect))
    }
}

/// Project an SVG viewBox point `(x, y)` onto `image_rect`.
#[must_use]
pub fn project_svg_point(svg_xy: [f32; 2], image_rect: Rect) -> Pos2 {
    let u = svg_xy[0] / SVG_WIDTH;
    let v = svg_xy[1] / SVG_HEIGHT;
    Pos2::new(
        image_rect.left() + u * image_rect.width(),
        image_rect.top() + v * image_rect.height(),
    )
}

/// All 9 programmable buttons on the Logitech G300/G300s, ordered by hardware index `1..=9`.
///
/// Coordinates are derived directly from the traced button paths in
/// `assets/logitech_g300s_outline.svg` (`viewBox="0 0 950 1655"`).
pub const BUTTON_HOTSPOTS: [ButtonHotspot; 9] = [
    ButtonHotspot {
        button: 1,
        code: "Button1",
        marker_tag: "1",
        position_label: "Left Click",
        svg_xy: [320.0, 280.0],
        side: CalloutSide::Left,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 2,
        code: "Button2",
        marker_tag: "2",
        position_label: "Right Click",
        svg_xy: [630.0, 280.0],
        side: CalloutSide::Right,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 3,
        code: "Button3",
        marker_tag: "3",
        position_label: "Middle Click",
        svg_xy: [475.0, 475.0],
        side: CalloutSide::Right,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 4,
        code: "G4",
        marker_tag: "G4",
        position_label: "Back Left",
        svg_xy: [145.0, 585.0],
        side: CalloutSide::Left,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 5,
        code: "G5",
        marker_tag: "G5",
        position_label: "Front Left",
        svg_xy: [156.0, 384.0],
        side: CalloutSide::Left,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 6,
        code: "G6",
        marker_tag: "G6",
        position_label: "Back Right",
        svg_xy: [805.0, 585.0],
        side: CalloutSide::Right,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 7,
        code: "G7",
        marker_tag: "G7",
        position_label: "Front Right",
        svg_xy: [793.0, 384.0],
        side: CalloutSide::Right,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 8,
        code: "G8",
        marker_tag: "G8",
        position_label: "Back Middle",
        svg_xy: [475.0, 782.0],
        side: CalloutSide::Right,
        elbow_svg_xy: None,
    },
    ButtonHotspot {
        button: 9,
        code: "G9",
        marker_tag: "G9",
        position_label: "Front Middle",
        svg_xy: [475.0, 680.0],
        side: CalloutSide::Left,
        // Route slightly downward before exiting left so the leader clears G4's bottom edge (y=690).
        elbow_svg_xy: Some([300.0, 742.0]),
    },
];

/// Left-column callout order (top to bottom) to prevent crossing leader lines.
pub const LEFT_COLUMN_BUTTONS: [u8; 4] = [1, 5, 4, 9];

/// Right-column callout order (top to bottom) to prevent crossing leader lines.
pub const RIGHT_COLUMN_BUTTONS: [u8; 5] = [2, 7, 3, 6, 8];

/// Polyline approximations (in SVG viewBox units) of the left and right G300s side LED strips.
pub const LEFT_LED_STRIP_SVG: &[[f32; 2]] = &[
    [104.0, 915.0],
    [128.0, 1005.0],
    [152.0, 1110.0],
    [168.0, 1215.0],
    [168.0, 1305.0],
];

pub const RIGHT_LED_STRIP_SVG: &[[f32; 2]] = &[
    [846.0, 915.0],
    [822.0, 1005.0],
    [798.0, 1110.0],
    [782.0, 1215.0],
    [782.0, 1305.0],
];

/// Look up hotspot metadata by 1-based hardware button index (`1..=9`).
#[must_use]
pub const fn hotspot(button: u8) -> &'static ButtonHotspot {
    &BUTTON_HOTSPOTS[(button - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_nine_buttons_are_indexed_and_partitioned_across_columns() {
        for button in 1..=9u8 {
            let h = hotspot(button);
            assert_eq!(h.button, button);
            let [u, v] = h.normalized_anchor();
            assert!((0.0..=1.0).contains(&u), "u out of bounds for {button}");
            assert!((0.0..=1.0).contains(&v), "v out of bounds for {button}");
        }

        let mut seen = [false; 9];
        for b in LEFT_COLUMN_BUTTONS.into_iter().chain(RIGHT_COLUMN_BUTTONS) {
            let idx = (b - 1) as usize;
            assert!(!seen[idx], "duplicate button {b} in callout columns");
            seen[idx] = true;
        }
        assert!(seen.into_iter().all(|present| present));
    }

    #[test]
    fn projection_maps_viewbox_corners_and_centers_linearly() {
        let rect = Rect::from_min_size(Pos2::new(100.0, 50.0), egui::vec2(190.0, 331.0));
        let middle = hotspot(3).project_anchor(rect);
        assert!((middle.x - 195.0).abs() < 0.01);
        assert!((middle.y - (50.0 + 331.0 * (475.0 / 1655.0))).abs() < 0.01);
    }
}
