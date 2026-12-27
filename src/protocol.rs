//! Builds the three HID feature reports exactly as the Windows program does.
//!
//! The layout was recovered from the original executable, and the tests compare
//! against packets its own code produced (tests/golden.json).
use crate::model::*;

/// Data sizes, without the leading report id byte.
pub const R4_LEN: usize = 58;
pub const R8_LEN: usize = 8;
pub const R6_LEN: usize = 0x478;

const MACRO_SIZE: usize = 0x80;
pub const MACRO_SLOTS: usize = 8;
const KEYS_AT: usize = 0x400;
const MODES: usize = 3;

/// Hardware position (1-based) of each button, in on-screen order.
const HW_KEY: [u32; BUTTONS] = [1, 2, 3, 5, 4, 6, 7, 8];
/// Key each button sends when it starts a program: F13 to F19 and F24, which
/// keyboards lack. F20 to F23 are left out: Linux gives them media functions.
pub const RUN_KEYS: [u8; BUTTONS] = [0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x73];

/// The 0x3325 sensor marker the original checks before writing anything.
pub fn sensor_ok(r4: &[u8]) -> bool {
    r4.len() == R4_LEN && r4[2] >> 4 == 0xb
}

/// DPI and lighting. `cur` is what the mouse currently holds.
pub fn report4(cur: &[u8], p: &Profile) -> Vec<u8> {
    let mut d = cur.to_vec();
    let active = p.dpi.iter().filter(|l| l.on).count() as u8;
    d[1] = (d[1] & 0xf0) | active;
    d[2] &= 0xf0;
    d[4..0x14].fill(0x80);
    for (i, l) in p.dpi.iter().enumerate() {
        d[4 + i] = (dpi_position(l.dpi) + 1) as u8 | if l.on { 0 } else { 0x80 };
    }

    d[0x2b..0x33].fill(0);
    d[0x2b..0x2b + DPI_LEVELS].copy_from_slice(&p.dpi_led);
    set_light(&mut d, p);
    d
}

/// Only the lighting bytes of report 4.
pub fn set_light(d: &mut [u8], p: &Profile) {
    let fx = &EFFECTS[p.effect];
    let light = &p.lights[p.effect];
    let shown = if fx.colors > 0 { fx.colors } else { 7 };
    let colors: Vec<[u8; 3]> =
        (0..shown).filter(|&i| light.enabled[i]).map(|i| light.colors[i]).collect();
    d[0x14] = fx.code << 4 | if fx.brightness { light.brightness } else { light.speed };
    d[0x15] = match fx.code {
        3 => colors.len() as u8,
        1 | 9 => if light.reverse { 0x80 } else { 0 },
        8 => if light.random { 0x80 } else { colors.len() as u8 },
        _ => 0,
    };
    d[0x16..0x2b].fill(0);
    for (i, c) in colors.iter().enumerate() {
        d[0x16 + i * 3..][..3].copy_from_slice(c);
    }
    d[0x33] = if fx.code == 0 { 0x22 } else { 0x20 };
}

/// Polling rate.
pub fn report8(cur: &[u8], p: &Profile) -> Vec<u8> {
    let mut d = cur.to_vec();
    d[0] = 1;
    d[1..4].fill(match p.polling_hz {
        125 => 1,
        250 => 2,
        1000 => 4,
        _ => 3,
    });
    d
}

/// Bytes the events of a macro take, to tell whether it fits.
pub fn macro_size(m: &Macro) -> usize {
    2 + m.events.iter().map(|e| if e.delay_ms > 0x7f { 4 } else { 2 }).sum::<usize>()
}

/// Room for events and the count, leaving the terminator.
pub const MACRO_CAPACITY: usize = MACRO_SIZE - 2;

fn encode_macro(m: &Macro) -> [u8; MACRO_SIZE] {
    let mut b = [0u8; MACRO_SIZE];
    b[..2].copy_from_slice(&m.count.max(1).to_be_bytes());
    let mut at = 2;
    for e in &m.events {
        let up = if e.down { 0 } else { 0x80 };
        let delay = e.delay_ms.clamp(1, 25_500);
        if delay > 0x7f {
            if at >= MACRO_SIZE - 5 {
                break;
            }
            b[at..at + 4].copy_from_slice(&[up | (delay % 100) as u8, e.code, (delay / 100) as u8, 3]);
            at += 4;
        } else {
            if at >= MACRO_SIZE - 3 {
                break;
            }
            b[at..at + 2].copy_from_slice(&[up | delay as u8, e.code]);
            at += 2;
        }
    }
    b
}

/// Distinct macros in use, in the order they get a slot.
pub fn used_macros(p: &Profile) -> Vec<u32> {
    let mut ids = Vec::new();
    for b in &p.buttons {
        if let Action::Macro(id) = b
            && !ids.contains(id)
        {
            ids.push(*id);
        }
    }
    ids
}

fn encode_action(a: &Action, macros: &[Macro], slots: &[u32]) -> u32 {
    match *a {
        Action::Left => 0xf010,
        Action::Right => 0xf110,
        Action::Middle => 0xf210,
        Action::Back => 0xf310,
        Action::Forward => 0xf410,
        Action::TripleFire => 0x130,
        Action::Disable => 0x150,
        Action::DpiUp => 0x2040,
        Action::DpiDown => 0x4040,
        Action::DpiLoop => 0x40,
        Action::DpiLock(n) => 0x8040 | (n as u32) << 8,
        Action::Media(code) => code,
        Action::Combo { mods, key1, key2 } => {
            0x60 | (mods as u32) << 8 | (key1 as u32) << 16 | (key2 as u32) << 24
        }
        Action::Fire { key, interval, count } => {
            0x20 | (key as u32) << 8 | (interval as u32) << 16 | (count as u32) << 24
        }
        Action::Run(_) => unreachable!("encoded by report6"),
        Action::Macro(id) => {
            let slot = slots.iter().position(|s| *s == id);
            match (macros.iter().find(|m| m.id == id), slot) {
                (Some(m), Some(slot)) => {
                    let mode = match m.mode {
                        LoopMode::Times => 1,
                        LoopMode::UntilReleased => 2,
                        LoopMode::UntilAnyKey => 4,
                    };
                    0x90 | mode << 8 | (slot as u32 + 1) << 12
                }
                _ => 0x150,
            }
        }
    }
}

/// Buttons and macros.
pub fn report6(p: &Profile, macros: &[Macro]) -> Vec<u8> {
    let mut d = vec![0u8; R6_LEN];
    let slots = used_macros(p);
    for (i, id) in slots.iter().enumerate().take(MACRO_SLOTS) {
        if let Some(m) = macros.iter().find(|m| m.id == *id) {
            d[i * MACRO_SIZE..][..MACRO_SIZE].copy_from_slice(&encode_macro(m));
        }
    }
    let defaults = Profile::default();
    for mode in 0..MODES {
        // Only the first mode is reachable on this mouse; the others stay at factory values.
        let buttons = if mode == 0 { &p.buttons } else { &defaults.buttons };
        let mut put = |hw: u32, code: u32| {
            let at = KEYS_AT + (mode * 10 + hw as usize - 1) * 4;
            d[at..at + 4].copy_from_slice(&(code | hw).to_le_bytes());
        };
        for (i, a) in buttons.iter().enumerate() {
            let code = match a {
                Action::Run(_) => 0x60 | (RUN_KEYS[i] as u32) << 16,
                _ => encode_action(a, macros, &slots),
            };
            put(HW_KEY[i], code);
        }
        put(9, 0x150);
        put(10, 0x150);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// Windows virtual key to HID, for the few keys the vectors use.
    fn vk(v: u64) -> u8 {
        match v {
            0x41..=0x5a => (v - 0x41 + 4) as u8,
            0x70..=0x7b => (v - 0x70 + 0x3a) as u8,
            0xa0 => 0xe1,
            0xf0..=0xf6 => v as u8,
            _ => panic!("vk {v:x}"),
        }
    }

    fn action(fid: u64, extra: &Value) -> Action {
        let ex = |o: &str| unhex(extra[o].as_str().unwrap());
        match fid {
            0x1000011 => Action::Left,
            0x1000012 => Action::Middle,
            0x1000013 => Action::Right,
            0x80000a2 => Action::Disable,
            0x80000a8 => Action::DpiUp,
            0x80000aa => Action::DpiLoop,
            0x4000021..=0x4000028 => Action::Media(MEDIA[(fid - 0x4000021) as usize].1),
            0x3000030..=0x3000032 => Action::Media(MEDIA[(fid - 0x3000030) as usize + 8].1),
            0x3000034 => Action::Media(MEDIA[11].1),
            0x80000a6 => Action::DpiLock(ex("32")[0]),
            0x80000a4 => {
                let b = ex("32");
                Action::Fire { count: b[0], interval: b[1], key: vk(b[2] as u64) }
            }
            0x20000a1 => {
                let b = ex("28");
                let k2 = if b[2] == 0 { 0 } else { vk(b[2] as u64) };
                Action::Combo { mods: b[0], key1: vk(b[1] as u64), key2: k2 }
            }
            0x5000000 => Action::Macro(u32::from_le_bytes(ex("24").try_into().unwrap())),
            _ => panic!("fid {fid:x}"),
        }
    }

    #[test]
    fn matches_original_program() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../tests/golden.json")).unwrap();
        assert!(cases.len() > 40);
        // What the emulated mouse answered when the vectors were made.
        let cur4: Vec<u8> = (0..R4_LEN)
            .map(|i| match i { 0 => 1, 1 => 2, 2 => 0xb3, _ => 0x40 + i as u8 })
            .collect();
        let cur8: Vec<u8> = (0x61..0x69).collect();
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let mut p = Profile::default();
            for (i, d) in c["dpi"].as_array().unwrap().iter().enumerate() {
                p.dpi[i] = DpiLevel { dpi: d[0].as_u64().unwrap() as u32, on: d[1].as_bool().unwrap() };
            }
            p.polling_hz = format!("{:x}", c["rate"].as_u64().unwrap()).parse().unwrap();
            if let Some(l) = c["led"].as_object() {
                p.effect = l["effect"].as_u64().unwrap() as usize;
                let lt = &mut p.lights[p.effect];
                lt.speed = l["speed"].as_u64().unwrap() as u8;
                lt.brightness = l["brightness"].as_u64().unwrap() as u8;
                lt.reverse = l["dir"] == 3;
                lt.random = l["random"] == 1;
                lt.enabled = [false; 7];
                for (i, rgb) in l["colors"].as_array().unwrap().iter().enumerate() {
                    lt.enabled[i] = true;
                    lt.colors[i] = [0, 1, 2].map(|k| rgb[k].as_u64().unwrap() as u8);
                }
            }
            // The vectors change all three modes; compare the first one here.
            for (k, v) in c["keys"].as_object().unwrap() {
                p.buttons[k.parse::<usize>().unwrap()] = action(v[0].as_u64().unwrap(), &v[1]);
            }
            let macros: Vec<Macro> = c["macros"].as_array().unwrap().iter().map(|m| Macro {
                id: m["id"].as_u64().unwrap() as u32,
                name: String::new(),
                mode: [LoopMode::Times, LoopMode::UntilReleased, LoopMode::UntilAnyKey][m["mode"].as_u64().unwrap() as usize],
                count: m["count"].as_u64().unwrap() as u16,
                events: m["events"].as_array().unwrap().iter().map(|e| MacroEvent {
                    code: vk(e[0].as_u64().unwrap()),
                    down: e[1] == 1,
                    delay_ms: e[2].as_u64().unwrap() as u32,
                }).collect(),
            }).collect();

            assert_eq!(report4(&cur4, &p), unhex(c["r4"].as_str().unwrap()), "report 4, {name} {}", c["led"]);
            assert_eq!(report8(&cur8, &p), unhex(c["r8"].as_str().unwrap()), "report 8, {name}");
            let (r6, want) = (report6(&p, &macros), unhex(c["r6"].as_str().unwrap()));
            assert_eq!(r6[..KEYS_AT + 40], want[..KEYS_AT + 40], "report 6, {name}");
            if name == "default" {
                assert_eq!(r6, want);
            }
        }
    }

    #[test]
    fn run_buttons_send_their_own_key() {
        let mut p = Profile::default();
        p.buttons[3] = Action::Run(1);
        // Same bytes as a key combination with that single key.
        let mut q = p.clone();
        q.buttons[3] = Action::Combo { mods: 0, key1: RUN_KEYS[3], key2: 0 };
        assert_eq!(report6(&p, &[]), report6(&q, &[]));
    }

    #[test]
    fn capacity_matches_encoder() {
        let ev = |delay_ms| MacroEvent { code: 4, down: true, delay_ms };
        for delay in [1, 500] {
            let mut m = Macro { id: 1, name: String::new(), mode: LoopMode::Times, count: 1, events: vec![] };
            loop {
                m.events.push(ev(delay));
                let written = encode_macro(&m)[2..].chunks(if delay > 127 { 4 } else { 2 }).filter(|c| c.len() > 1 && c[1] != 0).count();
                let fits = macro_size(&m) <= MACRO_CAPACITY;
                assert_eq!(fits, written == m.events.len(), "{} events of {delay} ms", m.events.len());
                if !fits {
                    break;
                }
            }
        }
    }
}
