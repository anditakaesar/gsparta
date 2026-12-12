use thiserror::Error;

use crate::protocol::Mode;

/// Top-level error type for `gsparta`.
#[derive(Debug, Error)]
pub enum Error {
    #[error("Logitech G300/G300s (046d:c246) not found")]
    DeviceNotFound,

    #[error(
        "USB access denied (insufficient permissions for 046d:c246); \
         install a udev rule or grant write access to the USB device node"
    )]
    PermissionDenied,

    #[error("USB error: {0}")]
    Usb(rusb::Error),

    #[error("invalid mode '{0}' (expected F3, F4, or F5)")]
    InvalidMode(String),

    #[error("invalid colour '{0}'")]
    InvalidColour(String),

    #[error("invalid report rate {0} (expected 125, 250, 500, or 1000)")]
    InvalidReportRate(u16),

    #[error("invalid DPI value {0} (expected 250..=4000)")]
    InvalidDpi(u16),

    #[error("invalid DPI slot {0} (expected 1..=4)")]
    InvalidDpiSlot(usize),

    #[error("invalid button index {0} (expected 1..=9)")]
    InvalidButton(u8),

    #[error("invalid numeric value '{value}' for {flag}")]
    InvalidNumber { flag: &'static str, value: String },

    #[error("invalid button binding '{value}': {reason}")]
    InvalidBinding { value: String, reason: String },

    #[error("unexpected HID report length: expected {expected}, got {actual}")]
    InvalidReportLength { expected: usize, actual: usize },

    #[error("unexpected active-mode status report: {0:02x?}")]
    InvalidStatusReport([u8; 4]),

    #[error("write verification failed for mode {0}: device readback did not match written config")]
    WriteVerificationFailed(Mode),

    #[error("mode must be selected with --modify before '{0}'")]
    ModeNotSelected(&'static str),

    #[error("import file contains no profiles (expected at least one of [f3], [f4], [f5])")]
    EmptyImportFile,

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TOML parse error: {0}")]
    TomlParse(#[from] toml::de::Error),

    #[error("TOML serialization error: {0}")]
    TomlSerialize(#[from] toml::ser::Error),

    #[error("JSON serialization error: {0}")]
    JsonSerialize(#[from] serde_json::Error),

    #[error("CLI argument error: {0}")]
    Cli(#[from] lexopt::Error),
}

impl From<rusb::Error> for Error {
    fn from(err: rusb::Error) -> Self {
        match err {
            rusb::Error::Access => Self::PermissionDenied,
            other => Self::Usb(other),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
