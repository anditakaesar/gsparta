use std::fmt;
use std::str::FromStr;

use crate::error::{Error, Result};

/// Mouse button / special action names indexed by `but[0] & 0x0f`.
pub const BUTTON_ACTIONS: [&str; 16] = [
    "NONE",
    "Button1",
    "Button2",
    "Button3",
    "Button6",
    "Button7",
    "Button8",
    "Button9",
    "Button10",
    "Button11",
    "DPIUp",
    "DPIDown",
    "DPICycle",
    "ModeSwitch",
    "DPIShift",
    "DPIDefault",
];

/// Modifier key names corresponding to bits `0..=7` of `but[1]` (HID codes `0xe0..=0xe7`).
pub const MODIFIERS: [&str; 8] = [
    "LeftCtrl",
    "LeftShift",
    "LeftAlt",
    "Super_L",
    "RightCtrl",
    "RightShift",
    "RightAlt",
    "Super_R",
];

/// USB HID keyboard usage names indexed by HID usage code (`0x00..=0xfe`).
#[rustfmt::skip]
pub const HID_KEYS: [&str; 255] = [
    "NONE", "UNKNOWN:01", "UNKNOWN:02", "UNKNOWN:03",
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M",
    "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0",
    "Enter", "Escape", "Backspace", "Tab", "Space",
    "-", "=", "[", "]", "\\", "NonUS#", ";", "'", "`", ",", ".", "/",
    "CapsLock",
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    "PrintScreen", "ScrollLock", "Pause", "Insert", "Home", "PageUp",
    "Delete", "End", "PageDown", "Right", "Left", "Down", "Up",
    "NumLock", "Num/", "Num*", "Num-", "Num+", "NumEnter",
    "Num1", "Num2", "Num3", "Num4", "Num5", "Num6", "Num7", "Num8", "Num9", "Num0", "Num.",
    "NonUS\\", "Application", "Power", "Num=",
    "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
    "Execute", "Help", "Menu", "Select", "Stop", "Again", "Undo", "Cut", "Copy", "Paste",
    "Find", "Mute", "VolumeUp", "VolumeDown",
    "UNKNOWN:82", "UNKNOWN:83", "UNKNOWN:84",
    "Num,", "AS400Num=",
    "UNKNOWN:87", "UNKNOWN:88", "UNKNOWN:89", "UNKNOWN:8a", "UNKNOWN:8b", "UNKNOWN:8c",
    "UNKNOWN:8d", "UNKNOWN:8e", "UNKNOWN:8f", "UNKNOWN:90", "UNKNOWN:91", "UNKNOWN:92",
    "UNKNOWN:93", "UNKNOWN:94", "UNKNOWN:95", "UNKNOWN:96", "UNKNOWN:97", "UNKNOWN:98",
    "UNKNOWN:99",
    "SysReq", "Cancel", "Clear", "Prior", "Return", "Separator", "Out", "Oper",
    "ClearAgain", "CrSelProps", "ExSel",
    "UNKNOWN:a5", "UNKNOWN:a6", "UNKNOWN:a7", "UNKNOWN:a8", "UNKNOWN:a9", "UNKNOWN:aa",
    "UNKNOWN:ab", "UNKNOWN:ac", "UNKNOWN:ad", "UNKNOWN:ae", "UNKNOWN:af",
    "Num00", "Num000", "Sep1000s", "SepDec", "CurrUnit", "CurrSubUnit",
    "Num(", "Num)", "Num{", "Num}", "NumTab", "NumBackspace",
    "NumA", "NumB", "NumC", "NumD", "NumE", "NumF",
    "NumXOR", "Num^", "Num%", "Num<", "Num>", "Num&", "Num&&", "Num|", "Num||",
    "Num:", "Num#", "NumSpace", "Num@", "Num!",
    "NumMemStore", "NumMemRecall", "NumMemClear", "NumMemAdd", "NumMemSub",
    "NumMemMul", "NumMemDiv", "NumPlusMinus", "NumClear", "NumClearEntry",
    "NumBinary", "NumOctal", "NumDecimal", "NumHex",
    "UNKNOWN:de", "UNKNOWN:df",
    "LeftCtrl", "LeftShift", "LeftAlt", "Super_L",
    "RightCtrl", "RightShift", "RightAlt", "Super_R",
    "UNKNOWN:e8", "UNKNOWN:e9", "UNKNOWN:ea", "UNKNOWN:eb", "UNKNOWN:ec", "UNKNOWN:ed",
    "UNKNOWN:ee", "UNKNOWN:ef", "UNKNOWN:f0", "UNKNOWN:f1", "UNKNOWN:f2", "UNKNOWN:f3",
    "UNKNOWN:f4", "UNKNOWN:f5", "UNKNOWN:f6", "UNKNOWN:f7", "UNKNOWN:f8", "UNKNOWN:f9",
    "UNKNOWN:fa", "UNKNOWN:fb", "UNKNOWN:fc", "UNKNOWN:fd", "UNKNOWN:fe",
];

/// Return the human-readable name for a USB HID key usage code.
#[must_use]
pub fn hid_key_name(code: u8) -> &'static str {
    HID_KEYS
        .get(usize::from(code))
        .copied()
        .unwrap_or("UNKNOWN:ff")
}

/// Look up a non-modifier USB HID key usage code by name (case-insensitive).
#[must_use]
pub fn hid_key_code(name: &str) -> Option<u8> {
    HID_KEYS.iter().enumerate().skip(1).find_map(|(idx, &key)| {
        if (0xe0..=0xe7).contains(&idx) || key.starts_with("UNKNOWN:") {
            return None;
        }
        key.eq_ignore_ascii_case(name).then_some(idx as u8)
    })
}

/// Iterate over all valid bindable non-modifier USB HID key names.
pub fn valid_hid_keys() -> impl Iterator<Item = &'static str> {
    HID_KEYS
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(idx, &key)| {
            if (0xe0..=0xe7).contains(&idx) || key.starts_with("UNKNOWN:") {
                None
            } else {
                Some(key)
            }
        })
}

/// Mouse button or hardware action stored in the low nibble of byte 0 of a button binding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ButtonAction {
    #[default]
    None = 0,
    Button1 = 1,
    Button2 = 2,
    Button3 = 3,
    Button6 = 4,
    Button7 = 5,
    Button8 = 6,
    Button9 = 7,
    Button10 = 8,
    Button11 = 9,
    DpiUp = 10,
    DpiDown = 11,
    DpiCycle = 12,
    ModeSwitch = 13,
    DpiShift = 14,
    DpiDefault = 15,
}

impl ButtonAction {
    #[must_use]
    pub const fn from_byte(b: u8) -> Self {
        match b & 0x0f {
            1 => Self::Button1,
            2 => Self::Button2,
            3 => Self::Button3,
            4 => Self::Button6,
            5 => Self::Button7,
            6 => Self::Button8,
            7 => Self::Button9,
            8 => Self::Button10,
            9 => Self::Button11,
            10 => Self::DpiUp,
            11 => Self::DpiDown,
            12 => Self::DpiCycle,
            13 => Self::ModeSwitch,
            14 => Self::DpiShift,
            15 => Self::DpiDefault,
            _ => Self::None,
        }
    }

    #[must_use]
    pub const fn as_byte(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        BUTTON_ACTIONS[self as usize]
    }

    /// Look up a mouse button or special action by name (case-insensitive, excluding `NONE`).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        BUTTON_ACTIONS
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(idx, &label)| {
                label
                    .eq_ignore_ascii_case(name)
                    .then_some(Self::from_byte(idx as u8))
            })
    }
}

impl fmt::Display for ButtonAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Bitmask of HID keyboard modifier keys stored in byte 1 of a button binding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const LEFT_CTRL: Self = Self(1 << 0);
    pub const LEFT_SHIFT: Self = Self(1 << 1);
    pub const LEFT_ALT: Self = Self(1 << 2);
    pub const SUPER_L: Self = Self(1 << 3);
    pub const RIGHT_CTRL: Self = Self(1 << 4);
    pub const RIGHT_SHIFT: Self = Self(1 << 5);
    pub const RIGHT_ALT: Self = Self(1 << 6);
    pub const SUPER_R: Self = Self(1 << 7);

    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Look up a single modifier bit by name (case-insensitive).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        MODIFIERS
            .iter()
            .enumerate()
            .find_map(|(bit, &label)| label.eq_ignore_ascii_case(name).then_some(Self(1 << bit)))
    }
}

/// Typed 3-byte binding for a single G300/G300s button (`[action, modifiers, hid_key]`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ButtonBinding {
    pub action: ButtonAction,
    pub modifiers: Modifiers,
    pub key: Option<u8>,
}

impl ButtonBinding {
    pub const UNBOUND: Self = Self {
        action: ButtonAction::None,
        modifiers: Modifiers::NONE,
        key: None,
    };

    #[must_use]
    pub const fn from_bytes(bytes: [u8; 3]) -> Self {
        Self {
            action: ButtonAction::from_byte(bytes[0]),
            modifiers: Modifiers::from_bits(bytes[1]),
            key: if bytes[2] == 0 { None } else { Some(bytes[2]) },
        }
    }

    #[must_use]
    pub const fn to_bytes(self) -> [u8; 3] {
        [
            self.action.as_byte(),
            self.modifiers.bits(),
            match self.key {
                Some(k) => k,
                None => 0,
            },
        ]
    }
}

impl fmt::Display for ButtonBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;

        for (bit, name) in MODIFIERS.iter().enumerate() {
            if self.modifiers.contains(Modifiers::from_bits(1 << bit)) {
                if !first {
                    f.write_str(" + ")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }

        if self.action != ButtonAction::None {
            if !first {
                f.write_str(" + ")?;
            }
            f.write_str(self.action.as_str())?;
            first = false;
        }

        if let Some(code) = self.key {
            if !first {
                f.write_str(" + ")?;
            }
            f.write_str(hid_key_name(code))?;
        }

        Ok(())
    }
}

impl FromStr for ButtonBinding {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("NONE") {
            return Ok(Self::UNBOUND);
        }

        let tokens = tokenize_binding(trimmed)?;
        let mut binding = Self::UNBOUND;

        for token in tokens {
            if let Some(modifier) = Modifiers::from_name(token) {
                binding.modifiers.insert(modifier);
            } else if let Some(action) = ButtonAction::from_name(token) {
                if binding.action != ButtonAction::None {
                    return Err(Error::InvalidBinding {
                        value: input.to_owned(),
                        reason: format!(
                            "multiple mouse actions ('{}' and '{action}') are not allowed",
                            binding.action
                        ),
                    });
                }
                binding.action = action;
            } else if let Some(code) = hid_key_code(token) {
                if let Some(prev) = binding.key {
                    return Err(Error::InvalidBinding {
                        value: input.to_owned(),
                        reason: format!(
                            "multiple keyboard keys ('{}' and '{token}') are not allowed",
                            hid_key_name(prev)
                        ),
                    });
                }
                binding.key = Some(code);
            } else {
                return Err(Error::InvalidBinding {
                    value: input.to_owned(),
                    reason: format!("unrecognized key or button '{token}'"),
                });
            }
        }

        Ok(binding)
    }
}

/// Split a `+`-delimited binding string while keeping `Num+` intact.
fn tokenize_binding(input: &str) -> Result<Vec<&str>> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut start = 0;
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'+' {
            let candidate = input[start..i].trim();
            // Keep `Num+` together as a single HID key token.
            if candidate.eq_ignore_ascii_case("Num") {
                let end = i + 1;
                let next_non_ws = input[end..].trim_start();
                if next_non_ws.is_empty() || next_non_ws.starts_with('+') {
                    tokens.push(input[start..end].trim());
                    // Advance past any whitespace and the optional delimiter `+`.
                    let ws_len = input[end..].len() - next_non_ws.len();
                    i = end + ws_len;
                    if i < bytes.len() && bytes[i] == b'+' {
                        i += 1;
                    }
                    start = i;
                    continue;
                }
            }

            if candidate.is_empty() {
                return Err(Error::InvalidBinding {
                    value: input.to_owned(),
                    reason: "unexpected empty component around '+'".to_owned(),
                });
            }
            tokens.push(candidate);
            i += 1;
            start = i;
        } else {
            i += 1;
        }
    }

    if start < bytes.len() {
        let tail = input[start..].trim();
        if tail.is_empty() {
            return Err(Error::InvalidBinding {
                value: input.to_owned(),
                reason: "trailing '+' with no key".to_owned(),
            });
        }
        tokens.push(tail);
    } else if input.trim_end().ends_with('+')
        && !tokens
            .last()
            .is_some_and(|t| t.eq_ignore_ascii_case("Num+"))
    {
        return Err(Error::InvalidBinding {
            value: input.to_owned(),
            reason: "trailing '+' with no key".to_owned(),
        });
    }

    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_bindings() {
        let b: ButtonBinding = "LeftCtrl+LeftShift+Tab".parse().unwrap();
        assert_eq!(b.to_bytes(), [0x00, 0x03, 0x2b]);
        assert_eq!(b.to_string(), "LeftCtrl + LeftShift + Tab");

        let b: ButtonBinding = "super_l + tab".parse().unwrap();
        assert_eq!(b.to_bytes(), [0x00, 0x08, 0x2b]);
        assert_eq!(b.to_string(), "Super_L + Tab");

        let b: ButtonBinding = "LeftCtrl + Button2".parse().unwrap();
        assert_eq!(b.to_bytes(), [0x02, 0x01, 0x00]);
        assert_eq!(b.to_string(), "LeftCtrl + Button2");

        let b: ButtonBinding = "ModeSwitch".parse().unwrap();
        assert_eq!(b.to_bytes(), [0x0d, 0x00, 0x00]);
        assert_eq!(b.to_string(), "ModeSwitch");

        let b: ButtonBinding = "NONE".parse().unwrap();
        assert_eq!(b, ButtonBinding::UNBOUND);
        assert_eq!(b.to_string(), "");
    }

    #[test]
    fn parses_num_plus_edge_cases() {
        let b: ButtonBinding = "Num+".parse().unwrap();
        assert_eq!(b.to_bytes(), [0x00, 0x00, 0x57]);
        assert_eq!(b.to_string(), "Num+");

        let b: ButtonBinding = "LeftCtrl+Num+".parse().unwrap();
        assert_eq!(b.to_bytes(), [0x00, 0x01, 0x57]);
        assert_eq!(b.to_string(), "LeftCtrl + Num+");

        let b: ButtonBinding = "Num+ + LeftAlt".parse().unwrap();
        assert_eq!(b.to_bytes(), [0x00, 0x04, 0x57]);
        assert_eq!(b.to_string(), "LeftAlt + Num+");
    }

    #[test]
    fn rejects_invalid_bindings() {
        assert!(matches!(
            "NotAKey".parse::<ButtonBinding>(),
            Err(Error::InvalidBinding { .. })
        ));
        assert!(matches!(
            "A+B".parse::<ButtonBinding>(),
            Err(Error::InvalidBinding { .. })
        ));
        assert!(matches!(
            "Button1+Button2".parse::<ButtonBinding>(),
            Err(Error::InvalidBinding { .. })
        ));
        assert!(matches!(
            "LeftCtrl+".parse::<ButtonBinding>(),
            Err(Error::InvalidBinding { .. })
        ));
        assert!(matches!(
            "UNKNOWN:01".parse::<ButtonBinding>(),
            Err(Error::InvalidBinding { .. })
        ));
    }
}
