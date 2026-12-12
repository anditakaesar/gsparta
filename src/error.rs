use thiserror::Error;

/// Top-level error type for `gsparta`.
#[derive(Debug, Error)]
pub enum Error {
    #[error("Logitech G300/G300s (046d:c246) not found or could not be opened")]
    DeviceNotFound,

    #[error("USB error: {0}")]
    Usb(#[from] rusb::Error),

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

    #[error("unexpected HID report length: expected {expected}, got {actual}")]
    InvalidReportLength { expected: usize, actual: usize },

    #[error("unexpected active-mode status report: {0:02x?}")]
    InvalidStatusReport([u8; 4]),

    #[error("mode must be selected with --modify before '{0}'")]
    ModeNotSelected(&'static str),

    #[error("CLI argument error: {0}")]
    Cli(#[from] lexopt::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
