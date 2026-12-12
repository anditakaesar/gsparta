use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::keys::ButtonBinding;
use crate::protocol::{Colour, MODE_REPORT_LEN, Mode, ModeConfig, ReportRate};

/// Human-readable representation of all 9 button bindings for TOML/JSON export & import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonsSnapshot {
    pub left: String,
    pub right: String,
    pub middle: String,
    pub g4: String,
    pub g5: String,
    pub g6: String,
    pub g7: String,
    pub g8: String,
    pub g9: String,
}

impl ButtonsSnapshot {
    fn as_array(&self) -> [&str; 9] {
        [
            &self.left,
            &self.right,
            &self.middle,
            &self.g4,
            &self.g5,
            &self.g6,
            &self.g7,
            &self.g8,
            &self.g9,
        ]
    }
}

/// Serializable snapshot of a single hardware mode profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSnapshot {
    pub colour: String,
    pub report_rate: u16,
    pub dpi: [u16; 4],
    pub default_dpi: usize,
    pub dpi_shift: u16,
    pub dpi_shift_enabled: bool,
    pub buttons: ButtonsSnapshot,
}

impl ProfileSnapshot {
    /// Convert a decoded [`ModeConfig`] into a serializable [`ProfileSnapshot`].
    #[must_use]
    pub fn from_config(cfg: &ModeConfig) -> Self {
        let colour = cfg
            .colour()
            .map_or_else(|| "invalid".to_owned(), |c| c.to_string());
        let report_rate = cfg.report_rate().map_or(0, ReportRate::hz);

        let mut dpi = [0u16; 4];
        let mut default_dpi = 1usize;
        for (slot, dst) in dpi.iter_mut().enumerate() {
            if let Ok((val, is_def)) = cfg.dpi(slot) {
                *dst = val;
                if is_def {
                    default_dpi = slot + 1;
                }
            }
        }

        let (dpi_shift, dpi_shift_enabled) = cfg.dpi_shift_raw();

        let fmt_btn = |n: u8| {
            let s = cfg.format_button(n).unwrap_or_default();
            if s.is_empty() { "NONE".to_owned() } else { s }
        };

        Self {
            colour,
            report_rate,
            dpi,
            default_dpi,
            dpi_shift,
            dpi_shift_enabled,
            buttons: ButtonsSnapshot {
                left: fmt_btn(1),
                right: fmt_btn(2),
                middle: fmt_btn(3),
                g4: fmt_btn(4),
                g5: fmt_btn(5),
                g6: fmt_btn(6),
                g7: fmt_btn(7),
                g8: fmt_btn(8),
                g9: fmt_btn(9),
            },
        }
    }

    /// Validate and encode this snapshot back into a 35-byte [`ModeConfig`] for `mode`.
    pub fn to_config(&self, mode: Mode) -> Result<ModeConfig> {
        let mut raw = [0u8; MODE_REPORT_LEN];
        raw[0] = mode.report_id() as u8;
        let mut cfg = ModeConfig::from_raw(raw);

        let colour: Colour = self.colour.parse()?;
        cfg.set_colour(colour);

        let rate = ReportRate::from_hz(self.report_rate)?;
        cfg.set_report_rate(rate);

        for (slot, &val) in self.dpi.iter().enumerate() {
            cfg.set_dpi(slot, val)?;
        }

        if !(1..=4).contains(&self.default_dpi) {
            return Err(Error::InvalidDpiSlot(self.default_dpi));
        }
        cfg.set_default_dpi(self.default_dpi - 1)?;

        cfg.set_dpi_shift(self.dpi_shift)?;
        if !self.dpi_shift_enabled {
            cfg.disable_dpi_shift();
        }

        for (idx, binding_str) in self.buttons.as_array().iter().enumerate() {
            let binding: ButtonBinding = binding_str.parse()?;
            cfg.set_button((idx + 1) as u8, binding)?;
        }

        Ok(cfg)
    }
}

/// JSON output envelope for `--print --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModeJson {
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(flatten)]
    pub profile: ProfileSnapshot,
}

impl ModeJson {
    #[must_use]
    pub fn from_config(mode: Mode, cfg: &ModeConfig, active: Option<bool>) -> Self {
        Self {
            mode: mode.to_string(),
            active,
            profile: ProfileSnapshot::from_config(cfg),
        }
    }
}

/// Multi-mode TOML profile file supporting full or partial (`f3` / `f4` / `f5`) backup and restore.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f3: Option<ProfileSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f4: Option<ProfileSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f5: Option<ProfileSnapshot>,
}

impl ProfilesFile {
    /// Serialize this profile collection as pretty-printed TOML.
    pub fn to_toml_string(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Parse a TOML profile file.
    pub fn from_toml_str(s: &str) -> Result<Self> {
        Ok(toml::from_str(s)?)
    }

    /// Decode all present profiles in this file into `(Mode, ModeConfig)` pairs.
    pub fn into_configs(&self) -> Result<Vec<(Mode, ModeConfig)>> {
        let mut out = Vec::new();
        if let Some(ref p) = self.f3 {
            out.push((Mode::F3, p.to_config(Mode::F3)?));
        }
        if let Some(ref p) = self.f4 {
            out.push((Mode::F4, p.to_config(Mode::F4)?));
        }
        if let Some(ref p) = self.f5 {
            out.push((Mode::F5, p.to_config(Mode::F5)?));
        }
        if out.is_empty() {
            return Err(Error::EmptyImportFile);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_round_trip_preserves_all_modes() {
        let f3 = ModeConfig::factory_default(Mode::F3);
        let f4 = ModeConfig::factory_default(Mode::F4);
        let f5 = ModeConfig::factory_default(Mode::F5);

        let file = ProfilesFile {
            f3: Some(ProfileSnapshot::from_config(&f3)),
            f4: Some(ProfileSnapshot::from_config(&f4)),
            f5: Some(ProfileSnapshot::from_config(&f5)),
        };

        let toml_text = file.to_toml_string().unwrap();
        let parsed = ProfilesFile::from_toml_str(&toml_text).unwrap();
        assert_eq!(parsed, file);

        let configs = parsed.into_configs().unwrap();
        assert_eq!(configs.len(), 3);
        assert_eq!(configs[0], (Mode::F3, f3));
        assert_eq!(configs[1], (Mode::F4, f4));
        assert_eq!(configs[2], (Mode::F5, f5));
    }

    #[test]
    fn partial_toml_import_decodes_present_mode_only() {
        let toml_text = r#"
[f4]
colour = "magenta"
report_rate = 1000
dpi = [500, 1000, 1500, 2000]
default_dpi = 2
dpi_shift = 500
dpi_shift_enabled = true

[f4.buttons]
left = "Button1"
right = "Button2"
middle = "Button3"
g4 = "Button6"
g5 = "Button7"
g6 = "LeftCtrl + Num+"
g7 = "NONE"
g8 = "ModeSwitch"
g9 = "DPICycle"
"#;

        let parsed = ProfilesFile::from_toml_str(toml_text).unwrap();
        let configs = parsed.into_configs().unwrap();
        assert_eq!(configs.len(), 1);
        let (mode, cfg) = &configs[0];
        assert_eq!(*mode, Mode::F4);
        assert_eq!(cfg.colour(), Some(Colour::Magenta));
        assert_eq!(cfg.format_button(6).unwrap(), "LeftCtrl + Num+");
        assert_eq!(cfg.format_button(7).unwrap(), "");
    }

    #[test]
    fn empty_toml_file_errors() {
        let parsed = ProfilesFile::from_toml_str("").unwrap();
        assert!(matches!(parsed.into_configs(), Err(Error::EmptyImportFile)));
    }
}
