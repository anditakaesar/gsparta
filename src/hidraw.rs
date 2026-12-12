use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::protocol::{
    DeviceStatus, MODE_REPORT_LEN, Mode, ModeConfig, PRODUCT_ID, STATUS_REPORT_LEN, VENDOR_ID,
};

/// Discovered `/dev/hidraw*` device paths for a single Logitech G300/G300s mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidrawPaths {
    /// Interface 0 (`/input0`): standard mouse HID reports (16-bit button bitmask + X/Y/wheel).
    pub mouse: Option<PathBuf>,
    /// Interface 1 (`/input1`): keyboard HID input (`0x01`), vendor input (`0x80`),
    /// and configuration feature reports (`0xF0`, `0xF3`..`0xF5`).
    pub vendor: PathBuf,
}

/// Decoded USB HID keyboard input report (`Report ID 0x01` on `input1`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyboardReport {
    /// 8-bit modifier key mask matching [`crate::keys::Modifiers`].
    pub modifiers: u8,
    /// Up to 5 simultaneously pressed USB HID key usage codes (`0` = empty slot).
    pub keys: [u8; 5],
}

/// Raw HID input events drained from one non-blocking `poll()` cycle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RawInputBatch {
    /// Latest 16-bit logical mouse button bitmask from `input0` (if any mouse report arrived).
    pub mouse_buttons: Option<u16>,
    /// Union of any mouse button bits observed pressed during this drain (catches sub-frame clicks).
    pub mouse_buttons_seen: u16,
    /// Latest keyboard report from `input1` `Report ID 0x01` (if any keyboard report arrived).
    pub keyboard: Option<KeyboardReport>,
    /// Any non-empty keyboard reports observed pressed during this drain (for fast key taps).
    pub keyboard_seen: Option<KeyboardReport>,
    /// True if an unsolicited vendor input report (`Report ID 0x80`) arrived on `input1`.
    pub vendor_event: bool,
}

/// Non-intrusive Linux `hidraw` handle to a Logitech G300/G300s.
///
/// Unlike `rusb`, `hidraw` communicates through the kernel `usbhid` driver without detaching it,
/// so feature report reads and live input monitoring never interrupt pointer movement or clicks.
pub struct G300sHidraw {
    vendor_fd: OwnedFd,
    mouse_fd: Option<OwnedFd>,
}

impl G300sHidraw {
    /// Discover and open the first connected Logitech G300/G300s via `/dev/hidraw*`.
    pub fn open() -> Result<Self> {
        let paths = discover_g300s_hidraw()?.ok_or(Error::DeviceNotFound)?;
        Self::open_paths(&paths)
    }

    /// Open explicit `hidraw` paths discovered via [`discover_g300s_hidraw`].
    pub fn open_paths(paths: &HidrawPaths) -> Result<Self> {
        // Feature report ioctls require O_RDWR on Linux kernels.
        let vendor_fd = open_nonblocking(&paths.vendor, libc::O_RDWR)?;
        let mouse_fd = paths
            .mouse
            .as_deref()
            .and_then(|path| open_nonblocking(path, libc::O_RDONLY).ok());

        Ok(Self {
            vendor_fd,
            mouse_fd,
        })
    }

    /// True if `input0` (mouse button stream) was opened alongside `input1`.
    #[must_use]
    pub const fn has_mouse_stream(&self) -> bool {
        self.mouse_fd.is_some()
    }

    /// Read the live hardware status (active mode + active DPI slot) via `HIDIOCGFEATURE(0xF0)`.
    pub fn read_status(&self) -> Result<DeviceStatus> {
        let mut buf = [0u8; STATUS_REPORT_LEN];
        let read = self.get_feature_report(0xf0, &mut buf)?;
        if read != STATUS_REPORT_LEN {
            return Err(Error::InvalidReportLength {
                expected: STATUS_REPORT_LEN,
                actual: read,
            });
        }
        DeviceStatus::from_status_report(buf)
    }

    /// Read the 35-byte configuration for `mode` via `HIDIOCGFEATURE(0xF3..0xF5)`.
    pub fn read_mode(&self, mode: Mode) -> Result<ModeConfig> {
        let mut buf = [0u8; MODE_REPORT_LEN];
        let read = self.get_feature_report(mode.report_id() as u8, &mut buf)?;
        if read != MODE_REPORT_LEN {
            return Err(Error::InvalidReportLength {
                expected: MODE_REPORT_LEN,
                actual: read,
            });
        }
        Ok(ModeConfig::from_raw(buf))
    }

    /// Read all 3 onboard hardware profiles (`F3`, `F4`, `F5`).
    pub fn read_all_modes(&self) -> Result<[ModeConfig; 3]> {
        Ok([
            self.read_mode(Mode::F3)?,
            self.read_mode(Mode::F4)?,
            self.read_mode(Mode::F5)?,
        ])
    }

    /// Wait up to `timeout_ms` for HID input events on `input0` / `input1` and drain them.
    pub fn poll_input(&self, timeout_ms: i32) -> Result<RawInputBatch> {
        let mut pfds = [
            libc::pollfd {
                fd: self.vendor_fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: self.mouse_fd.as_ref().map_or(-1, AsRawFd::as_raw_fd),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let nfds: libc::nfds_t = if self.mouse_fd.is_some() { 2 } else { 1 };

        // SAFETY: `pfds` is valid for `nfds` elements.
        let rc = unsafe { libc::poll(pfds.as_mut_ptr(), nfds, timeout_ms) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                return Ok(RawInputBatch::default());
            }
            return Err(map_io_err(err));
        }

        let fatal = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
        if (pfds[0].revents & fatal) != 0 || (nfds == 2 && (pfds[1].revents & fatal) != 0) {
            return Err(Error::DeviceNotFound);
        }

        let mut batch = RawInputBatch::default();

        if (pfds[0].revents & libc::POLLIN) != 0 {
            drain_vendor_reports(&self.vendor_fd, &mut batch)?;
        }
        if nfds == 2
            && (pfds[1].revents & libc::POLLIN) != 0
            && let Some(mouse_fd) = &self.mouse_fd
        {
            drain_mouse_reports(mouse_fd, &mut batch)?;
        }

        Ok(batch)
    }

    fn get_feature_report(&self, report_id: u8, buf: &mut [u8]) -> Result<usize> {
        buf[0] = report_id;
        let req = hidiocgfeature(buf.len());
        // SAFETY: `buf` is valid for `buf.len()` bytes and `req` encodes that exact length.
        let rc = unsafe { libc::ioctl(self.vendor_fd.as_raw_fd(), req, buf.as_mut_ptr()) };
        if rc < 0 {
            return Err(map_io_err(io::Error::last_os_error()));
        }
        Ok(rc as usize)
    }
}

/// Linux `HIDIOCGFEATURE(len)` ioctl request number (`_IOWR('H', 0x07, len)`).
const fn hidiocgfeature(len: usize) -> libc::Ioctl {
    ((3u64 << 30) | ((len as u64) << 16) | ((b'H' as u64) << 8) | 0x07) as libc::Ioctl
}

fn open_nonblocking(path: &Path, access: libc::c_int) -> Result<OwnedFd> {
    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid hidraw path"))?;
    let flags = access | libc::O_NONBLOCK | libc::O_CLOEXEC;
    // SAFETY: `c_path` is a valid NUL-terminated path string.
    let fd = unsafe { libc::open(c_path.as_ptr(), flags) };
    if fd < 0 {
        return Err(map_io_err(io::Error::last_os_error()));
    }
    // SAFETY: `fd` is a newly opened, valid file descriptor owned exclusively by us.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn map_io_err(err: io::Error) -> Error {
    match err.raw_os_error() {
        Some(libc::EACCES | libc::EPERM) => Error::PermissionDenied,
        Some(libc::ENODEV | libc::ENOENT | libc::ENXIO) => Error::DeviceNotFound,
        _ => Error::Io(err),
    }
}

fn read_nonblocking(fd: &OwnedFd, buf: &mut [u8]) -> Result<Option<usize>> {
    loop {
        // SAFETY: `buf` is valid for `buf.len()` writable bytes.
        let n = unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n >= 0 {
            return Ok(Some(n as usize));
        }
        let err = io::Error::last_os_error();
        match err.raw_os_error() {
            Some(libc::EAGAIN) => return Ok(None),
            Some(libc::EINTR) => continue,
            _ => return Err(map_io_err(err)),
        }
    }
}

fn drain_mouse_reports(fd: &OwnedFd, batch: &mut RawInputBatch) -> Result<()> {
    let mut buf = [0u8; 64];
    while let Some(len) = read_nonblocking(fd, &mut buf)? {
        if let Some(mask) = parse_mouse_button_mask(&buf[..len]) {
            batch.mouse_buttons = Some(mask);
            batch.mouse_buttons_seen |= mask;
        }
    }
    Ok(())
}

fn drain_vendor_reports(fd: &OwnedFd, batch: &mut RawInputBatch) -> Result<()> {
    let mut buf = [0u8; 64];
    while let Some(len) = read_nonblocking(fd, &mut buf)? {
        if len == 0 {
            continue;
        }
        match buf[0] {
            0x01 => {
                if let Some(kb) = parse_keyboard_report(&buf[..len]) {
                    batch.keyboard = Some(kb);
                    if kb.modifiers != 0 || kb.keys.iter().any(|&k| k != 0) {
                        batch.keyboard_seen = Some(kb);
                    }
                }
            }
            0x80 => {
                batch.vendor_event = true;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Extract the 16-bit logical mouse button mask from a G300s `input0` HID mouse report.
#[must_use]
pub fn parse_mouse_button_mask(report: &[u8]) -> Option<u16> {
    if report.len() < 2 {
        return None;
    }
    Some(u16::from_le_bytes([report[0], report[1]]))
}

/// Extract modifiers and up to 5 HID keycodes from a G300s `input1` `Report ID 0x01` packet.
#[must_use]
pub fn parse_keyboard_report(report: &[u8]) -> Option<KeyboardReport> {
    if report.len() < 7 || report[0] != 0x01 {
        return None;
    }
    Some(KeyboardReport {
        modifiers: report[1],
        keys: [report[2], report[3], report[4], report[5], report[6]],
    })
}

/// Discover `/dev/hidraw*` paths for the first connected Logitech G300/G300s (`046d:c246`).
pub fn discover_g300s_hidraw() -> Result<Option<HidrawPaths>> {
    discover_in_sysfs(Path::new("/sys/class/hidraw"))
}

fn discover_in_sysfs(sysfs_root: &Path) -> Result<Option<HidrawPaths>> {
    let entries = match fs::read_dir(sysfs_root) {
        Ok(rd) => rd,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(Error::Io(err)),
    };

    // Group `/input0` and `/input1` nodes by their shared USB physical bus prefix.
    let mut by_phys: BTreeMap<String, (Option<PathBuf>, Option<PathBuf>)> = BTreeMap::new();

    for entry in entries.flatten() {
        let name = entry.file_name();
        let uevent_path = entry.path().join("device/uevent");
        let Ok(contents) = fs::read_to_string(&uevent_path) else {
            continue;
        };

        let Some((base_phys, iface)) = parse_g300s_uevent(&contents) else {
            continue;
        };

        let dev_path = PathBuf::from("/dev").join(name);
        let slot = by_phys.entry(base_phys).or_default();
        match iface {
            0 => slot.0 = Some(dev_path),
            1 => slot.1 = Some(dev_path),
            _ => {}
        }
    }

    for (_phys, (mouse, vendor)) in by_phys {
        if let Some(vendor) = vendor {
            return Ok(Some(HidrawPaths { mouse, vendor }));
        }
    }

    Ok(None)
}

/// Parse a sysfs `hidraw/device/uevent` file and return `(usb_phys_prefix, interface_idx)`
/// if it belongs to a Logitech G300/G300s (`046d:c246`).
fn parse_g300s_uevent(contents: &str) -> Option<(String, u8)> {
    let mut matched_id = false;
    let mut phys = None;

    for line in contents.lines() {
        if let Some(id_val) = line.strip_prefix("HID_ID=") {
            let mut parts = id_val.split(':');
            let _bus = parts.next()?;
            let vid = u16::from_str_radix(parts.next()?, 16).ok()?;
            let pid = u16::from_str_radix(parts.next()?, 16).ok()?;
            if vid == VENDOR_ID && pid == PRODUCT_ID {
                matched_id = true;
            }
        } else if let Some(phys_val) = line.strip_prefix("HID_PHYS=") {
            phys = Some(phys_val.trim());
        }
    }

    if !matched_id {
        return None;
    }

    let phys = phys?;
    if let Some(prefix) = phys.strip_suffix("/input0") {
        Some((prefix.to_owned(), 0))
    } else {
        phys.strip_suffix("/input1")
            .map(|prefix| (prefix.to_owned(), 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_g300s_uevent_for_both_interfaces() {
        let input0 = "\
DRIVER=hid-generic
HID_ID=0003:0000046D:0000C246
HID_NAME=Logitech G300s Optical Gaming Mouse
HID_PHYS=usb-0000:11:00.0-12/input0
";
        let input1 = "\
DRIVER=hid-generic
HID_ID=0003:0000046D:0000C246
HID_NAME=Logitech G300s Optical Gaming Mouse
HID_PHYS=usb-0000:11:00.0-12/input1
";
        let other = "\
HID_ID=0003:0000046D:0000C52B
HID_PHYS=usb-0000:11:00.0-5/input0
";

        assert_eq!(
            parse_g300s_uevent(input0),
            Some(("usb-0000:11:00.0-12".to_owned(), 0))
        );
        assert_eq!(
            parse_g300s_uevent(input1),
            Some(("usb-0000:11:00.0-12".to_owned(), 1))
        );
        assert_eq!(parse_g300s_uevent(other), None);
    }

    #[test]
    fn decodes_mouse_and_keyboard_hid_reports() {
        assert_eq!(
            parse_mouse_button_mask(&[0x09, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
            Some(0x0009)
        );
        assert_eq!(parse_mouse_button_mask(&[0x01]), None);

        assert_eq!(
            parse_keyboard_report(&[0x01, 0x08, 0x2b, 0x00, 0x00, 0x00, 0x00]),
            Some(KeyboardReport {
                modifiers: 0x08,
                keys: [0x2b, 0, 0, 0, 0],
            })
        );
        assert_eq!(parse_keyboard_report(&[0x80, 0x01, 0, 0, 0, 0, 0]), None);
    }
}
