use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use crate::error::{Error, Result};
use crate::protocol::{Mode, ModeConfig};
use crate::usb::{G300sDevice, MouseTransport};

/// Origin of a displayed profile snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSource {
    Hardware,
    Demo,
}

/// Snapshot of the currently active profile for GUI display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveProfileSnapshot {
    pub mode: Mode,
    pub config: ModeConfig,
    /// Currently active hardware DPI slot index (`0..=3`, i.e. DPI `#1..=#4`).
    pub active_dpi_slot: usize,
    pub source: DataSource,
}

impl ActiveProfileSnapshot {
    /// Return the live active DPI value for [`Self::active_dpi_slot`].
    #[must_use]
    pub fn active_dpi(&self) -> Option<u16> {
        self.config
            .dpi(self.active_dpi_slot)
            .ok()
            .map(|(dpi, _)| dpi)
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
                detail: "No USB device matching 046d:c246 was detected.".to_owned(),
                hint: "Connect the mouse and select Refresh, or open Demo Preview to inspect the layout."
                    .to_owned(),
            },
            Error::PermissionDenied => Self {
                title: "USB permission denied".to_owned(),
                detail: "Insufficient permissions to open Logitech G300 / G300s (046d:c246)."
                    .to_owned(),
                hint: "Install contrib/99-logitech-g300s.rules in /etc/udev/rules.d/, reload udev rules, and select Refresh."
                    .to_owned(),
            },
            other => Self {
                title: "Could not read active mode".to_owned(),
                detail: other.to_string(),
                hint: "Check the USB connection and select Refresh to try again.".to_owned(),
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
    Ok(ActiveProfileSnapshot {
        mode: status.mode,
        config,
        active_dpi_slot: status.active_dpi_slot,
        source: DataSource::Hardware,
    })
}

/// Open the USB device, read the active mode and its config, and immediately drop the handle
/// so the Linux kernel HID driver reattaches without interrupting pointer usage.
pub fn read_active_profile_usb() -> Result<ActiveProfileSnapshot> {
    let device = G300sDevice::open()?;
    read_active_profile(&device)
}

/// Build an offline demo snapshot from stock Logitech G300s factory defaults.
#[must_use]
pub fn demo_snapshot(mode: Mode) -> ActiveProfileSnapshot {
    let config = ModeConfig::factory_default(mode);
    let active_dpi_slot = (0..4)
        .find(|&slot| matches!(config.dpi(slot), Ok((_, true))))
        .unwrap_or(0);
    ActiveProfileSnapshot {
        mode,
        config,
        active_dpi_slot,
        source: DataSource::Demo,
    }
}

/// Non-blocking background reader that performs USB queries off the egui frame thread.
#[derive(Default)]
pub struct HardwareReader {
    pending: Option<Receiver<std::result::Result<ActiveProfileSnapshot, ReadError>>>,
}

impl HardwareReader {
    /// True while a background USB read is currently in progress.
    #[must_use]
    pub const fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Start a background USB read if one is not already running.
    pub fn start_read(&mut self, ctx: egui::Context) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        thread::spawn(move || {
            let outcome = read_active_profile_usb().map_err(|err| ReadError::from_error(&err));
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
    }

    /// Poll for completion without blocking the UI thread.
    pub fn poll(&mut self) -> Option<std::result::Result<ActiveProfileSnapshot, ReadError>> {
        let rx = self.pending.as_ref()?;
        match rx.try_recv() {
            Ok(outcome) => {
                self.pending = None;
                Some(outcome)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                Some(Err(ReadError {
                    title: "Hardware read worker stopped unexpectedly".to_owned(),
                    detail: "The background USB reader exited before returning a result."
                        .to_owned(),
                    hint: "Select Refresh to try again.".to_owned(),
                }))
            }
        }
    }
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
        // F4's stored default is slot 1 (1000 DPI); simulate user having cycled to slot 3 (2500 DPI).
        let transport = MockReadOnlyTransport::new(Mode::F4, 3);
        let snap = read_active_profile(&transport).expect("mock read succeeds");

        assert_eq!(snap.mode, Mode::F4);
        assert_eq!(snap.active_dpi_slot, 3);
        assert_eq!(snap.active_dpi(), Some(2500));
        assert_eq!(snap.source, DataSource::Hardware);
        assert_eq!(snap.config, ModeConfig::factory_default(Mode::F4));
        assert!(!transport.primed.get(), "read must not prime");
        assert!(!transport.saved.get(), "read must not save");
        assert!(!transport.selected.get(), "read must not switch modes");
    }

    #[test]
    fn read_error_gives_actionable_permission_guidance() {
        let err = ReadError::from_error(&Error::PermissionDenied);
        assert!(err.title.contains("permission"));
        assert!(err.hint.contains("udev"));
    }

    #[test]
    fn demo_snapshot_returns_requested_mode_defaults() {
        let snap = demo_snapshot(Mode::F5);
        assert_eq!(snap.mode, Mode::F5);
        assert_eq!(snap.source, DataSource::Demo);
        assert_eq!(snap.config, ModeConfig::factory_default(Mode::F5));
    }
}
