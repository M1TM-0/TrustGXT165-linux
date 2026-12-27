//! HID usage codes: names, and translation from egui keys.
use eframe::egui::{Event, Key, Ui};

/// (code, name). 0xF0.. are the mouse buttons as the firmware numbers them.
pub const KEYS: &[(u8, &str)] = &[
    (0x04, "A"), (0x05, "B"), (0x06, "C"), (0x07, "D"), (0x08, "E"), (0x09, "F"), (0x0a, "G"),
    (0x0b, "H"), (0x0c, "I"), (0x0d, "J"), (0x0e, "K"), (0x0f, "L"), (0x10, "M"), (0x11, "N"),
    (0x12, "O"), (0x13, "P"), (0x14, "Q"), (0x15, "R"), (0x16, "S"), (0x17, "T"), (0x18, "U"),
    (0x19, "V"), (0x1a, "W"), (0x1b, "X"), (0x1c, "Y"), (0x1d, "Z"),
    (0x1e, "1"), (0x1f, "2"), (0x20, "3"), (0x21, "4"), (0x22, "5"), (0x23, "6"), (0x24, "7"),
    (0x25, "8"), (0x26, "9"), (0x27, "0"),
    (0x28, "Enter"), (0x29, "Esc"), (0x2a, "Backspace"), (0x2b, "Tab"), (0x2c, "Space"),
    (0x2d, "- _"), (0x2e, "= +"), (0x2f, "[ {  (BR: ´)"), (0x30, "] }  (BR: [)"), (0x31, "\\ |  (BR: ])"),
    (0x33, "; :  (BR: Ç)"), (0x34, "' \"  (BR: ~)"), (0x35, "Grave  (BR: ')"), (0x36, ", <"),
    (0x37, ". >"), (0x38, "/ ?  (BR: ;)"), (0x64, "ISO \\ |"), (0x87, "BR: / ?"),
    (0x39, "Caps Lock"),
    (0x3a, "F1"), (0x3b, "F2"), (0x3c, "F3"), (0x3d, "F4"), (0x3e, "F5"), (0x3f, "F6"),
    (0x40, "F7"), (0x41, "F8"), (0x42, "F9"), (0x43, "F10"), (0x44, "F11"), (0x45, "F12"),
    (0x46, "Print Screen"), (0x47, "Scroll Lock"), (0x48, "Pause"), (0x49, "Insert"),
    (0x4a, "Home"), (0x4b, "Page Up"), (0x4c, "Delete"), (0x4d, "End"), (0x4e, "Page Down"),
    (0x4f, "Right"), (0x50, "Left"), (0x51, "Down"), (0x52, "Up"),
    (0x53, "Num Lock"), (0x54, "Num /"), (0x55, "Num *"), (0x56, "Num -"), (0x57, "Num +"),
    (0x58, "Num Enter"), (0x59, "Num 1"), (0x5a, "Num 2"), (0x5b, "Num 3"), (0x5c, "Num 4"),
    (0x5d, "Num 5"), (0x5e, "Num 6"), (0x5f, "Num 7"), (0x60, "Num 8"), (0x61, "Num 9"),
    (0x62, "Num 0"), (0x63, "Num ."), (0x65, "Menu"),
    (0xe0, "Left Ctrl"), (0xe1, "Left Shift"), (0xe2, "Left Alt"), (0xe3, "Left Super"),
    (0xe4, "Right Ctrl"), (0xe5, "Right Shift"), (0xe6, "Right Alt"), (0xe7, "Right Super"),
    (0xf0, "Mouse Left"), (0xf1, "Mouse Right"), (0xf2, "Mouse Middle"),
];

pub fn name(code: u8) -> &'static str {
    KEYS.iter().find(|k| k.0 == code).map_or("?", |k| k.1)
}

pub fn is_modifier(code: u8) -> bool {
    (0xe0..=0xe7).contains(&code)
}

pub fn is_mouse(code: u8) -> bool {
    code >= 0xf0
}

fn from_physical(key: Key) -> Option<u8> {
    use Key::*;
    let k = key as u32;
    if key >= Num0 && key <= Num9 {
        let n = (k - Num0 as u32) as u8;
        return Some(if n == 0 { 0x27 } else { 0x1d + n });
    }
    if key >= A && key <= Z {
        return Some(0x04 + (k - A as u32) as u8);
    }
    if key >= F1 && key <= F12 {
        return Some(0x3a + (k - F1 as u32) as u8);
    }
    Some(match key {
        Enter => 0x28, Escape => 0x29, Backspace => 0x2a, Tab => 0x2b, Space => 0x2c,
        Minus => 0x2d, Equals | Plus => 0x2e, OpenBracket | OpenCurlyBracket => 0x2f,
        CloseBracket | CloseCurlyBracket => 0x30, Backslash | Pipe => 0x31,
        Semicolon | Colon => 0x33, Quote => 0x34, Backtick => 0x35, Comma => 0x36,
        Period => 0x37, Slash | Questionmark => 0x38, IntlBackslash => 0x64, CapsLock => 0x39,
        PrintScreen => 0x46, ScrollLock => 0x47, Pause => 0x48, Insert => 0x49, Home => 0x4a,
        PageUp => 0x4b, Delete => 0x4c, End => 0x4d, PageDown => 0x4e, ArrowRight => 0x4f,
        ArrowLeft => 0x50, ArrowDown => 0x51, ArrowUp => 0x52, NumLock => 0x53, Menu => 0x65,
        ControlLeft => 0xe0, ShiftLeft => 0xe1, AltLeft => 0xe2, SuperLeft => 0xe3,
        ControlRight => 0xe4, ShiftRight => 0xe5, AltRight => 0xe6, SuperRight => 0xe7,
        _ => return None,
    })
}

/// Key presses and releases of this frame, as (HID code, is_down).
///
/// The physical key is what matters: the mouse sends HID codes and the system
/// applies the keyboard layout afterwards.
pub fn events(ui: &Ui) -> Vec<(u8, bool)> {
    ui.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Key { repeat: true, .. } => None,
                Event::Key { key, physical_key, pressed, .. } => {
                    let code = match (physical_key, key) {
                        (Some(p), _) => from_physical(*p),
                        // The ABNT2 "/ ?" key has no egui position of its own.
                        (None, Key::Slash | Key::Questionmark) => Some(0x87),
                        (None, k) => from_physical(*k),
                    };
                    code.map(|c| (c, *pressed))
                }
                // egui swallows the press of these shortcuts.
                Event::Copy => Some((0x06, true)),
                Event::Cut => Some((0x1b, true)),
                Event::Paste(_) => Some((0x19, true)),
                _ => None,
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_codes() {
        for (k, c) in [(Key::A, 4), (Key::Z, 0x1d), (Key::Num1, 0x1e), (Key::Num9, 0x26), (Key::Num0, 0x27), (Key::F1, 0x3a), (Key::F12, 0x45)] {
            assert_eq!(from_physical(k), Some(c), "{k:?}");
        }
    }
}
