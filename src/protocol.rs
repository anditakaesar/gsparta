use std::fmt;
use std::str::FromStr;

use crate::error::{Error, Result};
use crate::keys::{ButtonAction, ButtonBinding, Modifiers};

/// Logitech G300 / G300s USB Vendor ID.
pub const VENDOR_ID: u16 = 0x046d;
/// Logitech G300 / G300s USB Product ID.
pub const PRODUCT_ID: u16 = 0xc246;
/// Length of a single mode configuration HID feature report.
pub const MODE_REPORT_LEN: usize = 35;
/// Length of the `0x03f0` device status HID feature report.
pub const STATUS_REPORT_LEN: usize = 4;

/// Byte offsets within the 35-byte mode report for buttons 1..=9.
pub const BUTTON_OFFSETS: [usize; 9] = [8, 11, 14, 17, 20, 23, 26, 29, 32];

/// Mouse hardware profile modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    F3 = 0,
    F4 = 1,
    F5 = 2,
}

impl Mode {
    /// All onboard hardware profile modes in order.
    pub const ALL: [Self; 3] = [Self::F3, Self::F4, Self::F5];

    /// USB HID report ID (`0xf3`, `0xf4`, `0xf5`) used for `GET_REPORT` / `SET_REPORT`.
    #[must_use]
    pub const fn report_id(self) -> u16 {
        match self {
            Self::F3 => 0xf3,
            Self::F4 => 0xf4,
            Self::F5 => 0xf5,
        }
    }

    /// Second byte of the `0x03f0` mode-switch control payload.
    #[must_use]
    pub const fn select_byte(self) -> u8 {
        match self {
            Self::F3 => 0x80,
            Self::F4 => 0x90,
            Self::F5 => 0xa0,
        }
    }

    /// Decode the active mode from a 4-byte `0x03f0` `GET_REPORT` status response.
    pub fn from_status_report(report: [u8; STATUS_REPORT_LEN]) -> Result<Self> {
        if report[0] != 0xf0 {
            return Err(Error::InvalidStatusReport(report));
        }
        match (report[1] >> 4) & 0x03 {
            0 => Ok(Self::F3),
            1 => Ok(Self::F4),
            2 => Ok(Self::F5),
            _ => Err(Error::InvalidStatusReport(report)),
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::F3 => f.write_str("F3"),
            Self::F4 => f.write_str("F4"),
            Self::F5 => f.write_str("F5"),
        }
    }
}

impl FromStr for Mode {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.to_ascii_uppercase().as_str() {
            "F3" => Ok(Self::F3),
            "F4" => Ok(Self::F4),
            "F5" => Ok(Self::F5),
            _ => Err(Error::InvalidMode(s.to_owned())),
        }
    }
}

/// Live hardware status decoded from the 4-byte `0x03f0` `GET_REPORT` response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceStatus {
    /// Currently active hardware profile (`F3`, `F4`, or `F5`).
    pub mode: Mode,
    /// Currently active DPI slot index (`0..=3`, corresponding to DPI #1..=#4).
    pub active_dpi_slot: usize,
}

impl DeviceStatus {
    /// Decode active mode and active DPI slot from a 4-byte `0x03f0` `GET_REPORT` status response.
    ///
    /// Byte 1 packs the active mode in bits `5..=4` (`0=F3`, `1=F4`, `2=F5`) and the
    /// active DPI slot index in bits `2..=1` (`0=#1`, `1=#2`, `2=#3`, `3=#4`).
    pub fn from_status_report(report: [u8; STATUS_REPORT_LEN]) -> Result<Self> {
        let mode = Mode::from_status_report(report)?;
        let active_dpi_slot = usize::from((report[1] >> 1) & 0x03);
        Ok(Self {
            mode,
            active_dpi_slot,
        })
    }
}

/// LED colour options supported by the G300/G300s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Colour {
    Black = 0,
    Red = 1,
    Green = 2,
    Yellow = 3,
    Blue = 4,
    Magenta = 5,
    Cyan = 6,
    White = 7,
}

impl Colour {
    #[must_use]
    pub const fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Black),
            1 => Some(Self::Red),
            2 => Some(Self::Green),
            3 => Some(Self::Yellow),
            4 => Some(Self::Blue),
            5 => Some(Self::Magenta),
            6 => Some(Self::Cyan),
            7 => Some(Self::White),
            _ => None,
        }
    }
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Black => "black",
            Self::Red => "red",
            Self::Green => "green",
            Self::Yellow => "yellow",
            Self::Blue => "blue",
            Self::Magenta => "magenta",
            Self::Cyan => "cyan",
            Self::White => "white",
        };
        f.write_str(name)
    }
}

impl FromStr for Colour {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "black" => Ok(Self::Black),
            "red" => Ok(Self::Red),
            "green" => Ok(Self::Green),
            "yellow" => Ok(Self::Yellow),
            "blue" => Ok(Self::Blue),
            "magenta" => Ok(Self::Magenta),
            "cyan" => Ok(Self::Cyan),
            "white" => Ok(Self::White),
            _ => Err(Error::InvalidColour(s.to_owned())),
        }
    }
}

/// USB polling report rate in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ReportRate {
    Hz1000 = 0,
    Hz125 = 1,
    Hz250 = 2,
    Hz500 = 3,
}

impl ReportRate {
    #[must_use]
    pub const fn hz(self) -> u16 {
        match self {
            Self::Hz1000 => 1000,
            Self::Hz125 => 125,
            Self::Hz250 => 250,
            Self::Hz500 => 500,
        }
    }

    #[must_use]
    pub const fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Hz1000),
            1 => Some(Self::Hz125),
            2 => Some(Self::Hz250),
            3 => Some(Self::Hz500),
            _ => None,
        }
    }

    pub fn from_hz(hz: u16) -> Result<Self> {
        match hz {
            1000 => Ok(Self::Hz1000),
            125 => Ok(Self::Hz125),
            250 => Ok(Self::Hz250),
            500 => Ok(Self::Hz500),
            _ => Err(Error::InvalidReportRate(hz)),
        }
    }
}

/// Fixed 35-byte mode configuration buffer matching the G300/G300s HID report layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeConfig {
    data: [u8; MODE_REPORT_LEN],
}

impl ModeConfig {
    /// Wrap a raw 35-byte HID report.
    #[must_use]
    pub const fn from_raw(data: [u8; MODE_REPORT_LEN]) -> Self {
        Self { data }
    }

    /// Construct the stock Logitech G300/G300s factory default configuration for `mode`.
    #[must_use]
    pub fn factory_default(mode: Mode) -> Self {
        let mut raw = [0u8; MODE_REPORT_LEN];
        raw[0] = mode.report_id() as u8;
        let mut cfg = Self::from_raw(raw);

        match mode {
            Mode::F3 => {
                cfg.set_colour(Colour::Cyan);
                cfg.set_report_rate(ReportRate::Hz500);
                let _ = cfg.set_dpi(0, 500);
                let _ = cfg.set_dpi(1, 1000);
                let _ = cfg.set_dpi(2, 1500);
                let _ = cfg.set_dpi(3, 2500);
                let _ = cfg.set_default_dpi(1);
                cfg.disable_dpi_shift();
                let _ = cfg.set_button(
                    1,
                    ButtonBinding {
                        action: ButtonAction::Button1,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    2,
                    ButtonBinding {
                        action: ButtonAction::Button2,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    3,
                    ButtonBinding {
                        action: ButtonAction::Button3,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    4,
                    ButtonBinding {
                        action: ButtonAction::Button6,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    5,
                    ButtonBinding {
                        action: ButtonAction::Button7,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    6,
                    ButtonBinding {
                        modifiers: Modifiers::LEFT_CTRL,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    7,
                    ButtonBinding {
                        modifiers: Modifiers::LEFT_ALT,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    8,
                    ButtonBinding {
                        action: ButtonAction::ModeSwitch,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    9,
                    ButtonBinding {
                        action: ButtonAction::DpiCycle,
                        ..ButtonBinding::UNBOUND
                    },
                );
            }
            Mode::F4 => {
                cfg.set_colour(Colour::White);
                cfg.set_report_rate(ReportRate::Hz1000);
                let _ = cfg.set_dpi(0, 500);
                let _ = cfg.set_dpi(1, 1000);
                let _ = cfg.set_dpi(2, 1500);
                let _ = cfg.set_dpi(3, 2500);
                let _ = cfg.set_default_dpi(1);
                let _ = cfg.set_dpi_shift(500);
                let _ = cfg.set_button(
                    1,
                    ButtonBinding {
                        action: ButtonAction::Button1,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    2,
                    ButtonBinding {
                        action: ButtonAction::Button2,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    3,
                    ButtonBinding {
                        action: ButtonAction::Button3,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    4,
                    ButtonBinding {
                        action: ButtonAction::Button6,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    5,
                    ButtonBinding {
                        action: ButtonAction::Button7,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    6,
                    ButtonBinding {
                        action: ButtonAction::DpiDown,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    7,
                    ButtonBinding {
                        action: ButtonAction::DpiUp,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    8,
                    ButtonBinding {
                        action: ButtonAction::ModeSwitch,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    9,
                    ButtonBinding {
                        action: ButtonAction::DpiShift,
                        ..ButtonBinding::UNBOUND
                    },
                );
            }
            Mode::F5 => {
                cfg.set_colour(Colour::Blue);
                cfg.set_report_rate(ReportRate::Hz500);
                let _ = cfg.set_dpi(0, 1000);
                let _ = cfg.set_dpi(1, 1000);
                let _ = cfg.set_dpi(2, 1000);
                let _ = cfg.set_dpi(3, 1000);
                let _ = cfg.set_default_dpi(0);
                cfg.disable_dpi_shift();
                let _ = cfg.set_button(
                    1,
                    ButtonBinding {
                        action: ButtonAction::Button1,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    2,
                    ButtonBinding {
                        action: ButtonAction::Button2,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    3,
                    ButtonBinding {
                        action: ButtonAction::Button3,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    4,
                    ButtonBinding {
                        action: ButtonAction::Button6,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    5,
                    ButtonBinding {
                        action: ButtonAction::Button7,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    6,
                    ButtonBinding {
                        modifiers: Modifiers::LEFT_CTRL,
                        key: Some(0x06),
                        ..ButtonBinding::UNBOUND
                    },
                ); // Ctrl+C
                let _ = cfg.set_button(
                    7,
                    ButtonBinding {
                        modifiers: Modifiers::LEFT_CTRL,
                        key: Some(0x19),
                        ..ButtonBinding::UNBOUND
                    },
                ); // Ctrl+V
                let _ = cfg.set_button(
                    8,
                    ButtonBinding {
                        action: ButtonAction::ModeSwitch,
                        ..ButtonBinding::UNBOUND
                    },
                );
                let _ = cfg.set_button(
                    9,
                    ButtonBinding {
                        modifiers: Modifiers::LEFT_CTRL,
                        key: Some(0x1b),
                        ..ButtonBinding::UNBOUND
                    },
                ); // Ctrl+X
            }
        }

        cfg
    }

    /// Borrow the underlying 35-byte HID report.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; MODE_REPORT_LEN] {
        &self.data
    }

    #[must_use]
    pub const fn colour(&self) -> Option<Colour> {
        Colour::from_byte(self.data[1])
    }

    pub fn set_colour(&mut self, colour: Colour) {
        self.data[1] = colour as u8;
    }

    #[must_use]
    pub const fn report_rate(&self) -> Option<ReportRate> {
        ReportRate::from_byte(self.data[2])
    }

    pub fn set_report_rate(&mut self, rate: ReportRate) {
        self.data[2] = rate as u8;
    }

    /// Read DPI value (250..=4000) and whether this slot is the default DPI (`slot` is 0..=3).
    pub fn dpi(&self, slot: usize) -> Result<(u16, bool)> {
        if slot >= 4 {
            return Err(Error::InvalidDpiSlot(slot + 1));
        }
        let raw = self.data[3 + slot];
        let is_default = (raw & 0x80) != 0;
        let nibble = u16::from(raw & 0x0f);
        let dpi = if nibble == 0 { 4000 } else { nibble * 250 };
        Ok((dpi, is_default))
    }

    /// Set DPI for `slot` (0..=3), quantized to 250 DPI steps (250..=4000).
    /// Returns the actual quantized DPI written.
    pub fn set_dpi(&mut self, slot: usize, dpi: u16) -> Result<u16> {
        if slot >= 4 {
            return Err(Error::InvalidDpiSlot(slot + 1));
        }
        if dpi < 250 {
            return Err(Error::InvalidDpi(dpi));
        }
        let val = if dpi >= 4000 {
            0
        } else {
            ((dpi / 250) & 0x0f) as u8
        };
        let real_dpi = if val == 0 { 4000 } else { u16::from(val) * 250 };
        self.data[3 + slot] = (self.data[3 + slot] & 0x80) | val;
        Ok(real_dpi)
    }

    /// Mark `slot` (0..=3) as the default DPI slot.
    pub fn set_default_dpi(&mut self, slot: usize) -> Result<()> {
        if slot >= 4 {
            return Err(Error::InvalidDpiSlot(slot + 1));
        }
        for byte in &mut self.data[3..=6] {
            *byte &= 0x3f;
        }
        self.data[3 + slot] |= 0x80;
        Ok(())
    }

    /// Read the DPI shift setting (`None` if disabled).
    #[must_use]
    pub const fn dpi_shift(&self) -> Option<u16> {
        let (dpi, enabled) = self.dpi_shift_raw();
        if enabled { Some(dpi) } else { None }
    }

    /// Read the stored DPI shift value and whether DPI shift is enabled.
    #[must_use]
    pub const fn dpi_shift_raw(&self) -> (u16, bool) {
        let raw = self.data[7];
        let enabled = (raw & 0x40) == 0;
        let nibble = (raw & 0x0f) as u16;
        let dpi = if nibble == 0 { 4000 } else { nibble * 250 };
        (dpi, enabled)
    }

    /// Set DPI shift value (250..=4000) and enable it.
    pub fn set_dpi_shift(&mut self, dpi: u16) -> Result<u16> {
        if dpi < 250 {
            return Err(Error::InvalidDpi(dpi));
        }
        let val = if dpi >= 4000 {
            0
        } else {
            ((dpi / 250) & 0x0f) as u8
        };
        let real_dpi = if val == 0 { 4000 } else { u16::from(val) * 250 };
        self.data[7] = val;
        Ok(real_dpi)
    }

    /// Enable DPI shift keeping its previously stored DPI value.
    pub fn enable_dpi_shift(&mut self) {
        self.data[7] &= 0xbf;
    }

    /// Disable DPI shift.
    pub fn disable_dpi_shift(&mut self) {
        self.data[7] |= 0x40;
    }

    /// Read the 3-byte binding tuple `[button_or_action, modifier, hid_key]` for `button` (1..=9).
    pub fn button_raw(&self, button: u8) -> Result<[u8; 3]> {
        let idx = usize::from(button.checked_sub(1).ok_or(Error::InvalidButton(button))?);
        let offset = *BUTTON_OFFSETS
            .get(idx)
            .ok_or(Error::InvalidButton(button))?;
        Ok([
            self.data[offset],
            self.data[offset + 1],
            self.data[offset + 2],
        ])
    }

    /// Write the 3-byte binding tuple for `button` (1..=9).
    pub fn set_button_raw(&mut self, button: u8, binding: [u8; 3]) -> Result<()> {
        let idx = usize::from(button.checked_sub(1).ok_or(Error::InvalidButton(button))?);
        let offset = *BUTTON_OFFSETS
            .get(idx)
            .ok_or(Error::InvalidButton(button))?;
        self.data[offset] = binding[0];
        self.data[offset + 1] = binding[1];
        self.data[offset + 2] = binding[2];
        Ok(())
    }

    /// Read the typed binding for `button` (1..=9).
    pub fn button(&self, button: u8) -> Result<ButtonBinding> {
        Ok(ButtonBinding::from_bytes(self.button_raw(button)?))
    }

    /// Set the typed binding for `button` (1..=9).
    pub fn set_button(&mut self, button: u8, binding: ButtonBinding) -> Result<()> {
        self.set_button_raw(button, binding.to_bytes())
    }

    /// Format a button's binding (modifiers, mouse button/action, and/or HID key) for display.
    pub fn format_button(&self, button: u8) -> Result<String> {
        Ok(self.button(button)?.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_f5_report() -> [u8; MODE_REPORT_LEN] {
        // Sample F5 mode HID feature report:
        // F5 04 03 02 84 06 08 44 | 010000 020000 ... 090000
        [
            0xf5, 0x04, 0x03, 0x02, 0x84, 0x06, 0x08, 0x44, 0x01, 0x00, 0x00, 0x02, 0x00, 0x00,
            0x03, 0x00, 0x00, 0x04, 0x00, 0x00, 0x05, 0x00, 0x00, 0x06, 0x00, 0x00, 0x07, 0x00,
            0x00, 0x08, 0x00, 0x00, 0x09, 0x00, 0x00,
        ]
    }

    #[test]
    fn parses_sample_report() {
        let cfg = ModeConfig::from_raw(sample_f5_report());
        assert_eq!(cfg.colour(), Some(Colour::Blue));
        assert_eq!(cfg.report_rate(), Some(ReportRate::Hz500));
        assert_eq!(cfg.dpi(0).unwrap(), (500, false));
        assert_eq!(cfg.dpi(1).unwrap(), (1000, true));
        assert_eq!(cfg.dpi(2).unwrap(), (1500, false));
        assert_eq!(cfg.dpi(3).unwrap(), (2000, false));
        assert_eq!(cfg.dpi_shift(), None);
        assert_eq!(cfg.button_raw(1).unwrap(), [0x01, 0x00, 0x00]);
        assert_eq!(cfg.button_raw(9).unwrap(), [0x09, 0x00, 0x00]);
    }

    #[test]
    fn mutates_colour_rate_dpi_and_shift() {
        let mut cfg = ModeConfig::from_raw(sample_f5_report());
        cfg.set_colour(Colour::Magenta);
        assert_eq!(cfg.colour(), Some(Colour::Magenta));

        cfg.set_report_rate(ReportRate::Hz1000);
        assert_eq!(cfg.report_rate(), Some(ReportRate::Hz1000));

        assert_eq!(cfg.set_dpi(0, 4000).unwrap(), 4000);
        cfg.set_default_dpi(0).unwrap();
        assert_eq!(cfg.dpi(0).unwrap(), (4000, true));
        assert_eq!(cfg.dpi(1).unwrap(), (1000, false));

        assert_eq!(cfg.set_dpi_shift(750).unwrap(), 750);
        assert_eq!(cfg.dpi_shift(), Some(750));
        cfg.disable_dpi_shift();
        assert_eq!(cfg.dpi_shift(), None);
        cfg.enable_dpi_shift();
        assert_eq!(cfg.dpi_shift(), Some(750));

        cfg.set_button_raw(6, [0x00, 0x01, 0x2b]).unwrap();
        assert_eq!(cfg.button_raw(6).unwrap(), [0x00, 0x01, 0x2b]);
        assert_eq!(cfg.format_button(6).unwrap(), "LeftCtrl + Tab");
        assert_eq!(cfg.format_button(1).unwrap(), "Button1");
    }

    #[test]
    fn rejects_invalid_inputs() {
        let mut cfg = ModeConfig::from_raw(sample_f5_report());
        assert!(matches!(cfg.dpi(4), Err(Error::InvalidDpiSlot(5))));
        assert!(matches!(cfg.set_dpi(0, 100), Err(Error::InvalidDpi(100))));
        assert!(matches!(cfg.button_raw(0), Err(Error::InvalidButton(0))));
        assert!(matches!(cfg.button_raw(10), Err(Error::InvalidButton(10))));
        assert!(matches!("F2".parse::<Mode>(), Err(Error::InvalidMode(_))));
    }

    #[test]
    fn decodes_active_mode_status_report() {
        assert_eq!(
            Mode::from_status_report([0xf0, 0x02, 0x00, 0x00]).unwrap(),
            Mode::F3
        );
        assert_eq!(
            Mode::from_status_report([0xf0, 0x12, 0x00, 0x00]).unwrap(),
            Mode::F4
        );
        assert_eq!(
            Mode::from_status_report([0xf0, 0x22, 0x00, 0x00]).unwrap(),
            Mode::F5
        );
        assert_eq!(
            Mode::from_status_report([0xf0, 0x80, 0x00, 0x00]).unwrap(),
            Mode::F3
        );
        assert_eq!(
            Mode::from_status_report([0xf0, 0x90, 0x00, 0x00]).unwrap(),
            Mode::F4
        );
        assert_eq!(
            Mode::from_status_report([0xf0, 0xa0, 0x00, 0x00]).unwrap(),
            Mode::F5
        );

        assert!(matches!(
            Mode::from_status_report([0xf1, 0x02, 0x00, 0x00]),
            Err(Error::InvalidStatusReport(_))
        ));
        assert!(matches!(
            Mode::from_status_report([0xf0, 0x32, 0x00, 0x00]),
            Err(Error::InvalidStatusReport(_))
        ));
    }

    #[test]
    fn decodes_device_status_mode_and_active_dpi_slot() {
        assert_eq!(
            DeviceStatus::from_status_report([0xf0, 0x00, 0x00, 0x00]).unwrap(),
            DeviceStatus {
                mode: Mode::F3,
                active_dpi_slot: 0,
            }
        );
        assert_eq!(
            DeviceStatus::from_status_report([0xf0, 0x02, 0x00, 0x00]).unwrap(),
            DeviceStatus {
                mode: Mode::F3,
                active_dpi_slot: 1,
            }
        );
        assert_eq!(
            DeviceStatus::from_status_report([0xf0, 0x14, 0x00, 0x00]).unwrap(),
            DeviceStatus {
                mode: Mode::F4,
                active_dpi_slot: 2,
            }
        );
        assert_eq!(
            DeviceStatus::from_status_report([0xf0, 0x26, 0x00, 0x00]).unwrap(),
            DeviceStatus {
                mode: Mode::F5,
                active_dpi_slot: 3,
            }
        );
    }

    #[test]
    fn builds_factory_defaults() {
        let f3 = ModeConfig::factory_default(Mode::F3);
        assert_eq!(f3.as_bytes()[0], 0xf3);
        assert_eq!(f3.colour(), Some(Colour::Cyan));
        assert_eq!(f3.report_rate(), Some(ReportRate::Hz500));
        assert_eq!(f3.dpi(1).unwrap(), (1000, true));
        assert_eq!(f3.dpi_shift(), None);
        assert_eq!(f3.format_button(8).unwrap(), "ModeSwitch");

        let f4 = ModeConfig::factory_default(Mode::F4);
        assert_eq!(f4.as_bytes()[0], 0xf4);
        assert_eq!(f4.colour(), Some(Colour::White));
        assert_eq!(f4.report_rate(), Some(ReportRate::Hz1000));
        assert_eq!(f4.dpi_shift(), Some(500));
        assert_eq!(f4.format_button(9).unwrap(), "DPIShift");

        let f5 = ModeConfig::factory_default(Mode::F5);
        assert_eq!(f5.as_bytes()[0], 0xf5);
        assert_eq!(f5.colour(), Some(Colour::Blue));
        assert_eq!(f5.format_button(6).unwrap(), "LeftCtrl + C");
        assert_eq!(f5.format_button(7).unwrap(), "LeftCtrl + V");
        assert_eq!(f5.format_button(9).unwrap(), "LeftCtrl + X");
    }
}
