use std::thread;
use std::time::Duration;

use rusb::{Context, DeviceHandle, Direction, Recipient, RequestType, UsbContext};

use crate::error::{Error, Result};
use crate::protocol::{
    DeviceStatus, MODE_REPORT_LEN, Mode, ModeConfig, PRODUCT_ID, STATUS_REPORT_LEN, VENDOR_ID,
};

const HID_REQ_GET_REPORT: u8 = 0x01;
const HID_REQ_SET_REPORT: u8 = 0x09;
const HID_INTERFACE: u8 = 1;
const USB_TIMEOUT: Duration = Duration::from_secs(1);

/// Transport abstraction over the Logitech G300/G300s HID device, enabling
/// hardware-independent testing of session and CLI workflows.
pub trait MouseTransport {
    /// Read the currently active hardware profile mode without issuing USB writes.
    fn active_mode(&self) -> Result<Mode>;

    /// Read the live hardware status (active mode and active DPI slot) without issuing USB writes.
    fn device_status(&self) -> Result<DeviceStatus> {
        Ok(DeviceStatus {
            mode: self.active_mode()?,
            active_dpi_slot: 0,
        })
    }

    /// Run the initialization sequence required before writing mode reports.
    fn prime(&self) -> Result<()>;

    /// Switch the active hardware profile mode (`F3`, `F4`, or `F5`).
    fn select_mode(&self, mode: Mode) -> Result<()>;

    /// Load the 35-byte configuration for `mode` from the mouse.
    fn load_mode(&self, mode: Mode) -> Result<ModeConfig>;

    /// Write the 35-byte configuration for `mode` to the mouse and verify readback.
    fn save_mode(&self, mode: Mode, config: &ModeConfig) -> Result<()>;
}

/// RAII wrapper around an opened Logitech G300/G300s USB HID interface.
///
/// Detaches the kernel HID driver on open and reattaches it automatically on [`Drop`].
pub struct G300sDevice {
    handle: DeviceHandle<Context>,
    iface: u8,
    detached_kernel: bool,
}

impl G300sDevice {
    /// Open the first connected Logitech G300/G300s and claim its HID control interface.
    pub fn open() -> Result<Self> {
        let context = Context::new()?;
        let device = context
            .devices()?
            .iter()
            .find(|dev| {
                dev.device_descriptor()
                    .map(|desc| desc.vendor_id() == VENDOR_ID && desc.product_id() == PRODUCT_ID)
                    .unwrap_or(false)
            })
            .ok_or(Error::DeviceNotFound)?;

        let handle = device.open()?;

        let mut detached_kernel = false;
        if handle.kernel_driver_active(HID_INTERFACE).unwrap_or(false) {
            handle.detach_kernel_driver(HID_INTERFACE)?;
            detached_kernel = true;
        }

        if let Err(err) = handle.claim_interface(HID_INTERFACE) {
            if detached_kernel {
                let _ = handle.attach_kernel_driver(HID_INTERFACE);
            }
            return Err(err.into());
        }

        Ok(Self {
            handle,
            iface: HID_INTERFACE,
            detached_kernel,
        })
    }

    /// Read the raw 4-byte `0x03f0` hardware status HID feature report (strictly read-only).
    pub fn status_report(&self) -> Result<[u8; STATUS_REPORT_LEN]> {
        let req_type = rusb::request_type(Direction::In, RequestType::Class, Recipient::Interface);
        let mut buf = [0u8; STATUS_REPORT_LEN];

        let read = self.handle.read_control(
            req_type,
            HID_REQ_GET_REPORT,
            0x03f0,
            u16::from(self.iface),
            &mut buf,
            USB_TIMEOUT,
        )?;

        if read != STATUS_REPORT_LEN {
            return Err(Error::InvalidReportLength {
                expected: STATUS_REPORT_LEN,
                actual: read,
            });
        }

        Ok(buf)
    }

    /// Read the currently active hardware profile mode (`F3`, `F4`, or `F5`).
    ///
    /// This performs a strictly read-only `HID GET_REPORT` on `0x03f0` and does not
    /// require calling [`Self::prime`].
    pub fn active_mode(&self) -> Result<Mode> {
        Mode::from_status_report(self.status_report()?)
    }

    /// Read the live hardware status (active mode and active DPI slot) from `0x03f0`.
    ///
    /// Strictly read-only; does not require calling [`Self::prime`].
    pub fn device_status(&self) -> Result<DeviceStatus> {
        DeviceStatus::from_status_report(self.status_report()?)
    }

    /// Run the G300/G300s initialization control-transfer sequence before writing modes.
    ///
    /// Note: this sequence writes `0x03f1 [f1, 00]`, which turns off the mouse LEDs until
    /// a mode is selected or switched, so read-only operations (`active_mode`, `load_mode`)
    /// should not call `prime()`.
    pub fn prime(&self) -> Result<()> {
        let req_type = rusb::request_type(Direction::Out, RequestType::Class, Recipient::Interface);

        let steps: &[(u16, &[u8])] = &[
            (0x03f0, &[0xf0, 0x42, 0x39, 0x00]),
            (0x03f2, &[0xf2, 0x4f]),
            (0x03f0, &[0xf0, 0x00, 0x00, 0x00]),
            (0x03f1, &[0xf1, 0x00]),
        ];

        for (value, payload) in steps {
            self.handle.write_control(
                req_type,
                HID_REQ_SET_REPORT,
                *value,
                u16::from(self.iface),
                payload,
                USB_TIMEOUT,
            )?;
            thread::sleep(Duration::from_millis(50));
        }

        self.handle.write_control(
            req_type,
            HID_REQ_SET_REPORT,
            0x03f0,
            u16::from(self.iface),
            &[0xf0, 0x42, 0x00, 0x00],
            USB_TIMEOUT,
        )?;
        Ok(())
    }

    /// Switch the active hardware profile mode (`F3`, `F4`, or `F5`).
    pub fn select_mode(&self, mode: Mode) -> Result<()> {
        let req_type = rusb::request_type(Direction::Out, RequestType::Class, Recipient::Interface);
        let payload = [0xf0, mode.select_byte(), 0x00, 0x00];

        self.handle.write_control(
            req_type,
            HID_REQ_SET_REPORT,
            0x03f0,
            u16::from(self.iface),
            &payload,
            USB_TIMEOUT,
        )?;
        thread::sleep(Duration::from_millis(10));
        Ok(())
    }

    /// Load the 35-byte configuration for `mode` from the mouse.
    pub fn load_mode(&self, mode: Mode) -> Result<ModeConfig> {
        let req_type = rusb::request_type(Direction::In, RequestType::Class, Recipient::Interface);
        let mut buf = [0u8; MODE_REPORT_LEN];

        let read = self.handle.read_control(
            req_type,
            HID_REQ_GET_REPORT,
            0x0300 | mode.report_id(),
            u16::from(self.iface),
            &mut buf,
            USB_TIMEOUT,
        )?;
        thread::sleep(Duration::from_millis(10));

        if read != MODE_REPORT_LEN {
            return Err(Error::InvalidReportLength {
                expected: MODE_REPORT_LEN,
                actual: read,
            });
        }

        Ok(ModeConfig::from_raw(buf))
    }

    /// Write the 35-byte configuration for `mode` to the mouse and verify readback.
    pub fn save_mode(&self, mode: Mode, config: &ModeConfig) -> Result<()> {
        let req_type = rusb::request_type(Direction::Out, RequestType::Class, Recipient::Interface);

        let written = self.handle.write_control(
            req_type,
            HID_REQ_SET_REPORT,
            0x0300 | mode.report_id(),
            u16::from(self.iface),
            config.as_bytes(),
            USB_TIMEOUT,
        )?;
        thread::sleep(Duration::from_millis(500));

        if written != MODE_REPORT_LEN {
            return Err(Error::InvalidReportLength {
                expected: MODE_REPORT_LEN,
                actual: written,
            });
        }

        let verified = self.load_mode(mode)?;
        if verified.as_bytes() != config.as_bytes() {
            return Err(Error::WriteVerificationFailed(mode));
        }

        Ok(())
    }
}

impl MouseTransport for G300sDevice {
    fn active_mode(&self) -> Result<Mode> {
        Self::active_mode(self)
    }

    fn device_status(&self) -> Result<DeviceStatus> {
        Self::device_status(self)
    }

    fn prime(&self) -> Result<()> {
        Self::prime(self)
    }

    fn select_mode(&self, mode: Mode) -> Result<()> {
        Self::select_mode(self, mode)
    }

    fn load_mode(&self, mode: Mode) -> Result<ModeConfig> {
        Self::load_mode(self, mode)
    }

    fn save_mode(&self, mode: Mode, config: &ModeConfig) -> Result<()> {
        Self::save_mode(self, mode, config)
    }
}

impl Drop for G300sDevice {
    fn drop(&mut self) {
        let _ = self.handle.release_interface(self.iface);
        if self.detached_kernel {
            let _ = self.handle.attach_kernel_driver(self.iface);
        }
    }
}
