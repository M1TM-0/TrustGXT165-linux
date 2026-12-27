//! Turns text into the key presses that type it.
use crate::model::MacroEvent;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Layout {
    Abnt2,
    Us,
}

const SHIFT: u8 = 0xe1;
const DELAY_MS: u32 = 10;

/// (code, plain and shifted characters)
const COMMON: &[(u8, &str)] = &[
    (0x1e, "1!"), (0x1f, "2@"), (0x20, "3#"), (0x21, "4$"), (0x22, "5%"), (0x24, "7&"), (0x25, "8*"),
    (0x26, "9("), (0x27, "0)"), (0x2d, "-_"), (0x2e, "=+"), (0x36, ",<"), (0x37, ".>"),
];
const US: &[(u8, &str)] = &[
    (0x23, "6^"), (0x2f, "[{"), (0x30, "]}"), (0x31, "\\|"), (0x33, ";:"), (0x34, "'\""), (0x35, "`~"), (0x38, "/?"),
];
const ABNT2: &[(u8, &str)] = &[
    (0x23, "6"), (0x30, "[{"), (0x31, "]}"), (0x33, "çÇ"), (0x35, "'\""), (0x38, ";:"), (0x64, "\\|"), (0x87, "/?"),
];
/// Accent keys of ABNT2: (code, shifted, the accent alone, plain letters, accented letters)
const ACCENTS: &[(u8, bool, char, &str, &str)] = &[
    (0x2f, false, '´', "aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
    (0x2f, true, '`', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
    (0x34, false, '~', "aonAON", "ãõñÃÕÑ"),
    (0x34, true, '^', "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
    (0x23, true, '¨', "aeiouAEIOU", "äëïöüÄËÏÖÜ"),
];

/// Keys for one character, as (code, shift). None: this layout cannot type it.
fn strokes(c: char, layout: Layout) -> Option<Vec<(u8, bool)>> {
    match c {
        'a'..='z' => return Some(vec![(c as u8 - b'a' + 4, false)]),
        'A'..='Z' => return Some(vec![(c as u8 - b'A' + 4, true)]),
        ' ' => return Some(vec![(0x2c, false)]),
        '\n' => return Some(vec![(0x28, false)]),
        '\t' => return Some(vec![(0x2b, false)]),
        _ => {}
    }
    let own = if layout == Layout::Us { US } else { ABNT2 };
    for (code, chars) in COMMON.iter().chain(own) {
        if let Some(i) = chars.chars().position(|x| x == c) {
            return Some(vec![(*code, i == 1)]);
        }
    }
    if layout == Layout::Abnt2 {
        for (code, shift, alone, plain, accented) in ACCENTS {
            if c == *alone {
                return Some(vec![(*code, *shift), (0x2c, false)]);
            }
            if let Some(i) = accented.chars().position(|x| x == c) {
                let mut keys = vec![(*code, *shift)];
                keys.extend(strokes(plain.chars().nth(i)?, layout)?);
                return Some(keys);
            }
        }
    }
    None
}

/// Err: the first character that cannot be typed.
pub fn events(text: &str, layout: Layout) -> Result<Vec<MacroEvent>, char> {
    let mut out = Vec::new();
    let mut push = |code, down| out.push(MacroEvent { code, down, delay_ms: DELAY_MS });
    let mut held = false;
    for c in text.chars() {
        for (code, shift) in strokes(c, layout).ok_or(c)? {
            // Shift stays down over consecutive capitals, which saves space.
            if shift != held {
                push(SHIFT, shift);
                held = shift;
            }
            push(code, true);
            push(code, false);
        }
    }
    if held {
        push(SHIFT, false);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_and_accents() {
        let keys = |s| events(s, Layout::Abnt2).unwrap().iter().map(|e| (e.code, e.down)).collect::<Vec<_>>();
        assert_eq!(keys("OI"), [(0xe1, true), (0x12, true), (0x12, false), (0x0c, true), (0x0c, false), (0xe1, false)]);
        assert_eq!(keys("é"), [(0x2f, true), (0x2f, false), (8, true), (8, false)]);
        assert_eq!(events("a€", Layout::Abnt2), Err('€'));
        assert_eq!(events("é", Layout::Us), Err('é'));
    }

    /// For comparing with xkbcli: cargo test dump_table -- --ignored --nocapture
    #[test]
    #[ignore]
    fn dump_table() {
        for (name, layout) in [("br", Layout::Abnt2), ("us", Layout::Us)] {
            for c in (32..=255u8).map(char::from) {
                if let Some(s) = strokes(c, layout).filter(|s| s.len() == 1) {
                    println!("KEY {name} {:x} {:x} {}", c as u32, s[0].0, s[0].1 as u8);
                }
            }
        }
        for (code, shift, alone, ..) in ACCENTS {
            println!("DEAD {:x} {code:x} {}", *alone as u32, *shift as u8);
        }
    }
}
