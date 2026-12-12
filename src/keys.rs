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
    HID_KEYS.get(usize::from(code)).copied().unwrap_or("UNKNOWN:ff")
}
