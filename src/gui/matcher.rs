use std::ops::{BitOr, BitOrAssign};

use crate::hidraw::KeyboardReport;
use crate::keys::{ButtonAction, ButtonBinding};
use crate::protocol::{DeviceStatus, ModeConfig};

/// Type-safe bitmask of physical Logitech G300/G300s buttons (`1..=9`, bit `button - 1`).
///
/// Kept distinct from logical `u16` HID mouse button masks so the two cannot be confused.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PhysicalButtons(u16);

impl PhysicalButtons {
    pub const EMPTY: Self = Self(0);

    /// Construct a mask containing a single 1-based physical button (`1..=9`).
    #[must_use]
    pub const fn from_button(button: u8) -> Self {
        debug_assert!(button >= 1 && button <= 9);
        Self(1u16 << (button - 1))
    }

    /// True if no buttons are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// True if `button` (`1..=9`) is set in this mask.
    #[must_use]
    pub const fn contains(self, button: u8) -> bool {
        (self.0 & Self::from_button(button).0) != 0
    }

    /// Set `button` (`1..=9`) in this mask.
    pub fn insert(&mut self, button: u8) {
        self.0 |= Self::from_button(button).0;
    }

    /// Return buttons present in `self` that are not present in `other`.
    #[must_use]
    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Iterate over all 1-based physical button indices (`1..=9`) set in this mask.
    pub fn iter(self) -> impl Iterator<Item = u8> {
        (1..=9u8).filter(move |&b| self.contains(b))
    }
}

impl BitOr for PhysicalButtons {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for PhysicalButtons {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Map a logical mouse [`ButtonAction`] (`Button1`..=`Button11`) to its bit in the
/// 16-bit `input0` HID mouse button report mask.
#[must_use]
pub const fn hid_mouse_button_bit(action: ButtonAction) -> Option<u16> {
    let byte = action.as_byte();
    if byte >= 1 && byte <= 9 {
        Some(1u16 << (byte - 1))
    } else {
        None
    }
}

/// True if `action` is handled internally by the mouse firmware (not emitted as a mouse button).
#[must_use]
pub const fn is_hardware_action(action: ButtonAction) -> bool {
    matches!(
        action,
        ButtonAction::DpiUp
            | ButtonAction::DpiDown
            | ButtonAction::DpiCycle
            | ButtonAction::ModeSwitch
            | ButtonAction::DpiShift
            | ButtonAction::DpiDefault
    )
}

/// Reverse-match live mouse-button and keyboard HID reports against `cfg` to compute
/// which physical buttons (`1..=9`) are currently pressed.
#[must_use]
pub fn match_pressed_buttons(
    cfg: &ModeConfig,
    mouse_buttons: u16,
    keyboard: KeyboardReport,
) -> PhysicalButtons {
    // First pass: evaluate bindings that involve a mouse button or a modifier+key combo,
    // recording which modifier bits and keycodes are already consumed by more-specific combos.
    let mut pressed = PhysicalButtons::EMPTY;
    let mut consumed_mods = 0u8;
    let mut consumed_keys = [0u8; 9];
    let mut consumed_key_len = 0usize;

    for button in 1..=9u8 {
        let Ok(binding) = cfg.button(button) else {
            continue;
        };
        if binding == ButtonBinding::UNBOUND || is_hardware_action(binding.action) {
            continue;
        }

        let mouse_bit = hid_mouse_button_bit(binding.action);
        let mods = binding.modifiers.bits();
        let key = binding.key;

        let is_mod_only = mouse_bit.is_none() && key.is_none() && mods != 0;
        let is_bare_key_only = mouse_bit.is_none() && key.is_some() && mods == 0;
        if is_mod_only || is_bare_key_only {
            continue;
        }

        if binding_matches(mouse_bit, mods, key, mouse_buttons, keyboard) {
            pressed.insert(button);
            consumed_mods |= mods;
            if let Some(k) = key {
                consumed_keys[consumed_key_len] = k;
                consumed_key_len += 1;
            }
        }
    }

    // Second pass: evaluate bare-key and modifier-only bindings unless already subsumed
    // by an active combo binding in the same profile.
    for button in 1..=9u8 {
        let Ok(binding) = cfg.button(button) else {
            continue;
        };
        if binding == ButtonBinding::UNBOUND || is_hardware_action(binding.action) {
            continue;
        }

        let mouse_bit = hid_mouse_button_bit(binding.action);
        let mods = binding.modifiers.bits();
        let key = binding.key;

        if mouse_bit.is_none() && key.is_none() && mods != 0 {
            if (keyboard.modifiers & mods) == mods && (consumed_mods & mods) != mods {
                pressed.insert(button);
            }
        } else if mouse_bit.is_none()
            && mods == 0
            && let Some(k) = key
            && keyboard.keys.contains(&k)
            && !consumed_keys[..consumed_key_len].contains(&k)
        {
            pressed.insert(button);
        }
    }

    pressed
}

fn binding_matches(
    mouse_bit: Option<u16>,
    mods: u8,
    key: Option<u8>,
    mouse_buttons: u16,
    keyboard: KeyboardReport,
) -> bool {
    if let Some(bit) = mouse_bit
        && (mouse_buttons & bit) == 0
    {
        return false;
    }
    if mods != 0 && (keyboard.modifiers & mods) != mods {
        return false;
    }
    if let Some(k) = key
        && !keyboard.keys.contains(&k)
    {
        return false;
    }
    true
}

/// Infer which physical button(s) (`1..=9`) triggered a live hardware status transition
/// (such as `ModeSwitch` or `DPICycle`), returning a mask to flash briefly in the UI.
#[must_use]
pub fn match_status_transition(
    prev: DeviceStatus,
    next: DeviceStatus,
    prev_cfg: &ModeConfig,
    next_cfg: &ModeConfig,
) -> PhysicalButtons {
    if prev.mode != next.mode {
        let from_prev = buttons_with_action(prev_cfg, ButtonAction::ModeSwitch);
        if !from_prev.is_empty() {
            return from_prev;
        }
        return buttons_with_action(next_cfg, ButtonAction::ModeSwitch);
    }

    if prev.active_dpi_slot != next.active_dpi_slot {
        let mut mask = PhysicalButtons::EMPTY;
        let stepped_up = next.active_dpi_slot == prev.active_dpi_slot + 1;
        let stepped_down = prev.active_dpi_slot == next.active_dpi_slot + 1;
        let cycled_forward = next.active_dpi_slot == (prev.active_dpi_slot + 1) % 4;
        let landed_on_default = matches!(next_cfg.dpi(next.active_dpi_slot), Ok((_, true)));

        if stepped_up {
            mask |= buttons_with_action(next_cfg, ButtonAction::DpiUp);
        }
        if stepped_down {
            mask |= buttons_with_action(next_cfg, ButtonAction::DpiDown);
        }
        if cycled_forward {
            mask |= buttons_with_action(next_cfg, ButtonAction::DpiCycle);
        }
        if mask.is_empty() && landed_on_default {
            mask |= buttons_with_action(next_cfg, ButtonAction::DpiDefault);
        }
        if mask.is_empty() {
            mask |= buttons_with_action(next_cfg, ButtonAction::DpiCycle)
                | buttons_with_action(next_cfg, ButtonAction::DpiUp)
                | buttons_with_action(next_cfg, ButtonAction::DpiDown)
                | buttons_with_action(next_cfg, ButtonAction::DpiDefault);
        }
        return mask;
    }

    PhysicalButtons::EMPTY
}

fn buttons_with_action(cfg: &ModeConfig, target: ButtonAction) -> PhysicalButtons {
    let mut mask = PhysicalButtons::EMPTY;
    for button in 1..=9u8 {
        if let Ok(binding) = cfg.button(button)
            && binding.action == target
        {
            mask.insert(button);
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use crate::keys::{ButtonBinding, Modifiers};
    use crate::protocol::Mode;

    use super::*;

    #[test]
    fn matches_standard_and_extra_mouse_buttons() {
        let cfg = ModeConfig::factory_default(Mode::F3);
        let pressed = match_pressed_buttons(&cfg, 0x0001 | 0x0008, KeyboardReport::default());
        assert!(pressed.contains(1));
        assert!(pressed.contains(4));
        assert!(!pressed.contains(2));
        assert!(!pressed.contains(5));
        assert_eq!(pressed.iter().collect::<Vec<_>>(), vec![1, 4]);
    }

    #[test]
    fn prefers_specific_modifier_key_combo_over_bare_modifier_or_key() {
        let mut cfg = ModeConfig::factory_default(Mode::F5);
        cfg.set_button(
            4,
            ButtonBinding {
                modifiers: Modifiers::LEFT_CTRL,
                ..ButtonBinding::UNBOUND
            },
        )
        .unwrap();
        cfg.set_button(
            5,
            ButtonBinding {
                key: Some(0x06),
                ..ButtonBinding::UNBOUND
            },
        )
        .unwrap();

        let ctrl_c = KeyboardReport {
            modifiers: Modifiers::LEFT_CTRL.bits(),
            keys: [0x06, 0, 0, 0, 0],
        };
        assert_eq!(
            match_pressed_buttons(&cfg, 0, ctrl_c),
            PhysicalButtons::from_button(6),
            "only G6 (LeftCtrl+C) should highlight"
        );

        let bare_ctrl = KeyboardReport {
            modifiers: Modifiers::LEFT_CTRL.bits(),
            keys: [0; 5],
        };
        assert_eq!(
            match_pressed_buttons(&cfg, 0, bare_ctrl),
            PhysicalButtons::from_button(4)
        );

        let bare_c = KeyboardReport {
            modifiers: 0,
            keys: [0x06, 0, 0, 0, 0],
        };
        assert_eq!(
            match_pressed_buttons(&cfg, 0, bare_c),
            PhysicalButtons::from_button(5)
        );
    }

    #[test]
    fn infers_mode_switch_and_dpi_cycle_pulses_from_status_transitions() {
        let f3 = ModeConfig::factory_default(Mode::F3);
        let f4 = ModeConfig::factory_default(Mode::F4);

        let mode_pulse = match_status_transition(
            DeviceStatus {
                mode: Mode::F3,
                active_dpi_slot: 1,
            },
            DeviceStatus {
                mode: Mode::F4,
                active_dpi_slot: 1,
            },
            &f3,
            &f4,
        );
        assert_eq!(mode_pulse, PhysicalButtons::from_button(8));

        let dpi_pulse = match_status_transition(
            DeviceStatus {
                mode: Mode::F3,
                active_dpi_slot: 3,
            },
            DeviceStatus {
                mode: Mode::F3,
                active_dpi_slot: 0,
            },
            &f3,
            &f3,
        );
        assert_eq!(dpi_pulse, PhysicalButtons::from_button(9));
    }
}
