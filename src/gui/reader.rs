use std::array;

use crate::error::{Error, Result};
use crate::protocol::{Mode, ModeConfig};
use crate::usb::MouseTransport;

/// Origin of a displayed profile snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSource {
    Hardware,
    Demo,
}

/// Snapshot of the currently active profile for GUI display, with button labels pre-formatted
/// so the UI frame loop performs zero per-frame string decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveProfileSnapshot {
    pub mode: Mode,
    pub config: ModeConfig,
    /// Currently active hardware DPI slot index (`0..=3`, i.e. DPI `#1..=#4`).
    pub active_dpi_slot: usize,
    pub source: DataSource,
    button_labels: [String; 9],
}

impl ActiveProfileSnapshot {
    /// Construct a snapshot and pre-format all 9 button binding labels once.
    #[must_use]
    pub fn new(mode: Mode, config: ModeConfig, active_dpi_slot: usize, source: DataSource) -> Self {
        let button_labels = array::from_fn(|idx| {
            let text = config.format_button((idx + 1) as u8).unwrap_or_default();
            if text.is_empty() {
                "NONE".to_owned()
            } else {
                text
            }
        });
        Self {
            mode,
            config,
            active_dpi_slot,
            source,
            button_labels,
        }
    }

    /// Return the live active DPI value for [`Self::active_dpi_slot`].
    #[must_use]
    pub fn active_dpi(&self) -> Option<u16> {
        self.config
            .dpi(self.active_dpi_slot)
            .ok()
            .map(|(dpi, _)| dpi)
    }

    /// Borrow the pre-formatted binding label for 1-based physical button `button` (`1..=9`).
    #[must_use]
    pub fn binding_label(&self, button: u8) -> &str {
        self.button_labels
            .get(usize::from(button.saturating_sub(1)))
            .map_or("NONE", String::as_str)
    }
}

/// Actionable, user-facing error message from a hardware read attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadError {
    pub title: String,
    pub detail: String,
    pub hint: String,
}

impl ReadError {
    #[must_use]
    pub fn from_error(err: &Error) -> Self {
        match err {
            Error::DeviceNotFound => Self {
                title: "Logitech G300 / G300s not found".to_owned(),
                detail: "Waiting for a Logitech G300 / G300s (046d:c246) hidraw device...".to_owned(),
                hint: "Connect the mouse — gsparta-gui will attach automatically, or open Demo Preview."
                    .to_owned(),
            },
            Error::PermissionDenied => Self {
                title: "HID permission denied".to_owned(),
                detail: "Insufficient permissions to open Logitech G300 / G300s (046d:c246)."
                    .to_owned(),
                hint: "Install contrib/99-logitech-g300s.rules in /etc/udev/rules.d/ and reload udev rules; gsparta-gui will attach automatically."
                    .to_owned(),
            },
            other => Self {
                title: "Could not read mouse status".to_owned(),
                detail: other.to_string(),
                hint: "Check the USB connection — gsparta-gui will reconnect automatically."
                    .to_owned(),
            },
        }
    }
}

/// Strictly read-only query of the active hardware mode, active DPI slot, and profile configuration.
///
/// Never calls `prime()` and never writes to the mouse.
pub fn read_active_profile<T: MouseTransport>(transport: &T) -> Result<ActiveProfileSnapshot> {
    let status = transport.device_status()?;
    let config = transport.load_mode(status.mode)?;
    Ok(ActiveProfileSnapshot::new(
        status.mode,
        config,
        status.active_dpi_slot,
        DataSource::Hardware,
    ))
}

/// Build an offline demo snapshot from stock Logitech G300s factory defaults.
#[must_use]
pub fn demo_snapshot(mode: Mode) -> ActiveProfileSnapshot {
    let config = ModeConfig::factory_default(mode);
    let active_dpi_slot = (0..4)
        .find(|&slot| matches!(config.dpi(slot), Ok((_, true))))
        .unwrap_or(0);
    ActiveProfileSnapshot::new(mode, config, active_dpi_slot, DataSource::Demo)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crate::protocol::DeviceStatus;

    use super::*;

    struct MockReadOnlyTransport {
        active: Mode,
        active_dpi_slot: usize,
        configs: [ModeConfig; 3],
        primed: Cell<bool>,
        saved: Cell<bool>,
        selected: Cell<bool>,
    }

    impl MockReadOnlyTransport {
        fn new(active: Mode, active_dpi_slot: usize) -> Self {
            Self {
                active,
                active_dpi_slot,
                configs: [
                    ModeConfig::factory_default(Mode::F3),
                    ModeConfig::factory_default(Mode::F4),
                    ModeConfig::factory_default(Mode::F5),
                ],
                primed: Cell::new(false),
                saved: Cell::new(false),
                selected: Cell::new(false),
            }
        }
    }

    impl MouseTransport for MockReadOnlyTransport {
        fn active_mode(&self) -> Result<Mode> {
            Ok(self.active)
        }

        fn device_status(&self) -> Result<DeviceStatus> {
            Ok(DeviceStatus {
                mode: self.active,
                active_dpi_slot: self.active_dpi_slot,
            })
        }

        fn prime(&self) -> Result<()> {
            self.primed.set(true);
            Ok(())
        }

        fn select_mode(&self, _mode: Mode) -> Result<()> {
            self.selected.set(true);
            Ok(())
        }

        fn load_mode(&self, mode: Mode) -> Result<ModeConfig> {
            Ok(self.configs[mode as usize].clone())
        }

        fn save_mode(&self, _mode: Mode, _config: &ModeConfig) -> Result<()> {
            self.saved.set(true);
            Ok(())
        }
    }

    #[test]
    fn read_active_profile_is_strictly_read_only() {
        let transport = MockReadOnlyTransport::new(Mode::F4, 3);
        let snap = read_active_profile(&transport).expect("mock read succeeds");

        assert_eq!(snap.mode, Mode::F4);
        assert_eq!(snap.active_dpi_slot, 3);
        assert_eq!(snap.active_dpi(), Some(2500));
        assert_eq!(snap.binding_label(8), "ModeSwitch");
        assert_eq!(snap.binding_label(9), "DPIShift");
        assert_eq!(snap.source, DataSource::Hardware);
        assert_eq!(snap.config, ModeConfig::factory_default(Mode::F4));
        assert!(!transport.primed.get(), "read must not prime");
        assert!(!transport.saved.get(), "read must not save");
        assert!(!transport.selected.get(), "read must not switch modes");
    }

    #[test]
    fn read_error_gives_actionable_auto_reconnect_guidance() {
        let perm = ReadError::from_error(&Error::PermissionDenied);
        assert!(perm.title.contains("permission"));
        assert!(perm.hint.contains("udev"));
        assert!(!perm.hint.contains("Refresh"));

        let generic = ReadError::from_error(&Error::InvalidMode("F9".to_owned()));
        assert!(!generic.hint.contains("Refresh"));
    }

    #[test]
    fn demo_snapshot_returns_requested_mode_defaults() {
        let snap = demo_snapshot(Mode::F5);
        assert_eq!(snap.mode, Mode::F5);
        assert_eq!(snap.source, DataSource::Demo);
        assert_eq!(snap.config, ModeConfig::factory_default(Mode::F5));
        assert_eq!(snap.binding_label(6), "LeftCtrl + C");
    }
}
