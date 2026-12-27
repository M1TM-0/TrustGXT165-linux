//! What the user edits: profiles, button actions, lighting and macros.
use serde::{Deserialize, Serialize};

pub const BUTTONS: usize = 8;
pub const DPI_LEVELS: usize = 6;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Action {
    Left,
    Right,
    Middle,
    Forward,
    Back,
    TripleFire,
    Disable,
    DpiUp,
    DpiDown,
    DpiLoop,
    /// 1..=10, meaning 200..=1100 DPI while held.
    DpiLock(u8),
    /// Bit pattern from [`MEDIA`].
    Media(u32),
    Combo { mods: u8, key1: u8, key2: u8 },
    Fire { key: u8, interval: u8, count: u8 },
    /// Macro id.
    Macro(u32),
    /// Id of a [`Launch`]. The mouse only sends a key; the background service starts the command.
    Run(u32),
}

/// A program or command a button can start.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Launch {
    pub id: u32,
    pub name: String,
    pub command: String,
}

/// Same entries as the original "Multimedia" menu.
pub const MEDIA: &[(&str, u32)] = &[
    ("Media Player", 0x1_0070),
    ("Play/Pause", 0x870),
    ("Stop", 0x470),
    ("Previous", 0x270),
    ("Next", 0x170),
    ("Volume up", 0x4070),
    ("Volume down", 0x8070),
    ("Mute", 0x1070),
    ("Email", 0x10_0070),
    ("Calculator", 0x20_0070),
    ("Explorer", 0x2_0070),
    ("Home page", 0x200_0070),
];

pub fn dpi_lock_value(n: u8) -> u32 {
    100 + 100 * n as u32
}

impl Action {
    pub fn label(&self, macros: &[Macro], commands: &[Launch]) -> String {
        match *self {
            Action::Left => "Left Button".into(),
            Action::Right => "Right Button".into(),
            Action::Middle => "Middle Button".into(),
            Action::Forward => "Forward".into(),
            Action::Back => "Back".into(),
            Action::TripleFire => "Triple fire".into(),
            Action::Disable => "Disable".into(),
            Action::DpiUp => "DPI +".into(),
            Action::DpiDown => "DPI -".into(),
            Action::DpiLoop => "DPI Loop".into(),
            Action::DpiLock(n) => format!("DPI Lock {}", dpi_lock_value(n)),
            Action::Media(m) => MEDIA.iter().find(|x| x.1 == m).map_or("Multimedia", |x| x.0).into(),
            Action::Combo { mods, key1, key2 } => {
                let mut parts: Vec<&str> = Vec::new();
                for (bit, name) in MODS {
                    if mods & bit != 0 {
                        parts.push(name);
                    }
                }
                for k in [key1, key2] {
                    if k != 0 {
                        parts.push(crate::keys::name(k).split("  (").next().unwrap());
                    }
                }
                parts.join(" + ")
            }
            Action::Fire { key, .. } => format!("Fire: {}", crate::keys::name(key)),
            Action::Macro(id) => match macros.iter().find(|m| m.id == id) {
                Some(m) => format!("Macro: {}", m.name),
                None => "Macro: (missing)".into(),
            },
            Action::Run(id) => match commands.iter().find(|c| c.id == id) {
                Some(c) => format!("Open: {}", c.name),
                None => "Open: (missing)".into(),
            },
        }
    }
}

pub const MODS: [(u8, &str); 8] = [
    (0x01, "Ctrl"), (0x02, "Shift"), (0x04, "Alt"), (0x08, "Super"),
    (0x10, "RCtrl"), (0x20, "RShift"), (0x40, "RAlt"), (0x80, "RSuper"),
];

pub struct EffectInfo {
    pub name: &'static str,
    /// Value the firmware uses.
    pub code: u8,
    pub speed: bool,
    pub brightness: bool,
    pub direction: bool,
    pub random: bool,
    pub colors: usize,
}

const fn fx(name: &'static str, code: u8, o: [usize; 5]) -> EffectInfo {
    EffectInfo { name, code, speed: o[0] != 0, brightness: o[1] != 0, direction: o[2] != 0, random: o[3] != 0, colors: o[4] }
}

pub const EFFECTS: [EffectInfo; 12] = [
    fx("Colorful Streaming", 1, [1, 0, 1, 0, 0]),
    fx("Static", 2, [0, 1, 0, 0, 1]),
    fx("Static breathing", 3, [1, 0, 0, 0, 7]),
    fx("Tail", 4, [1, 0, 0, 0, 0]),
    fx("Breathing", 5, [1, 0, 0, 0, 0]),
    fx("Rainbow / Zones", 6, [0, 0, 0, 0, 7]),
    fx("Flicker", 7, [0, 0, 0, 0, 2]),
    fx("Response", 8, [1, 0, 0, 1, 7]),
    fx("Streaming", 9, [1, 0, 1, 0, 0]),
    fx("Wave", 10, [1, 0, 0, 0, 0]),
    fx("Trailing", 11, [1, 0, 0, 0, 0]),
    fx("Off", 0, [0, 0, 0, 0, 0]),
];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Light {
    /// 1..=3
    pub speed: u8,
    /// 1..=9
    pub brightness: u8,
    pub reverse: bool,
    pub random: bool,
    pub colors: [[u8; 3]; 7],
    pub enabled: [bool; 7],
}

impl Default for Light {
    fn default() -> Self {
        Light {
            speed: 2,
            brightness: 9,
            reverse: false,
            random: false,
            colors: [
                [0xff, 0, 0], [0, 0, 0xff], [0, 0xff, 0], [0x80, 0, 0xff],
                [0xfa, 0xc6, 0x03], [0xfa, 0x03, 0x6a], [0xfa, 0, 0xfa],
            ],
            enabled: [true, true, true, true, true, true, false],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct DpiLevel {
    pub dpi: u32,
    pub on: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub buttons: [Action; BUTTONS],
    pub dpi: [DpiLevel; DPI_LEVELS],
    /// LED color shown for each level, a code from [`DPI_COLORS`].
    pub dpi_led: [u8; DPI_LEVELS],
    pub polling_hz: u32,
    /// Index into [`EFFECTS`].
    pub effect: usize,
    /// Settings are remembered per effect, as in the original.
    pub lights: Vec<Light>,
}

impl Default for Profile {
    fn default() -> Self {
        use Action::*;
        Profile {
            name: "Profile1".into(),
            buttons: [Left, Right, Middle, Forward, Back, DpiUp, DpiDown, TripleFire],
            dpi: [800, 1600, 2400, 3200, 4000, 5000].map(|dpi| DpiLevel { dpi, on: true }),
            dpi_led: [5, 4, 2, 6, 3, 1],
            polling_hz: 500,
            effect: 0,
            lights: {
                let mut lights = vec![Light::default(); EFFECTS.len()];
                lights[ZONES].enabled = [true; LEDS];
                lights
            },
        }
    }
}

impl Profile {
    /// Repairs values a hand-edited or imported file could have broken.
    pub fn sanitize(&mut self) {
        self.effect = self.effect.min(EFFECTS.len() - 1);
        self.lights.resize(EFFECTS.len(), Light::default());
        for l in &mut self.lights {
            l.speed = l.speed.clamp(1, 3);
            l.brightness = l.brightness.clamp(1, 9);
            if !l.enabled.contains(&true) {
                l.enabled[0] = true;
            }
        }
        for c in &mut self.dpi_led {
            *c = (*c).clamp(1, 7);
        }
        // Every LED has a place here: an unchecked color would shift the next ones.
        let zones = &mut self.lights[ZONES];
        if zones.enabled != [true; LEDS] {
            let on: Vec<_> = (0..LEDS).filter(|&i| zones.enabled[i]).map(|i| zones.colors[i]).collect();
            zones.colors = std::array::from_fn(|i| on.get(i).copied().unwrap_or_default());
            zones.enabled = [true; LEDS];
        }
        for d in &mut self.dpi {
            d.dpi = DPI_STEPS()[dpi_position(d.dpi)];
        }
        if !self.dpi.iter().any(|d| d.on) {
            self.dpi[0].on = true;
        }
        if ![125, 250, 500, 1000].contains(&self.polling_hz) {
            self.polling_hz = 500;
        }
        for b in &mut self.buttons {
            match b {
                Action::DpiLock(n) => *n = (*n).clamp(1, 10),
                Action::Fire { interval, count, .. } => {
                    *interval = (*interval).max(5);
                    *count = (*count).max(1);
                }
                Action::Media(m) if !MEDIA.iter().any(|x| x.1 == *m) => *b = Action::Disable,
                _ => {}
            }
        }
        if !self.buttons.contains(&Action::Left) {
            self.buttons[0] = Action::Left;
        }
    }
}

/// Colors the firmware has for the DPI levels.
pub const DPI_COLORS: [(u8, &str, [u8; 3]); 7] = [
    (1, "Red", [255, 0, 0]),
    (2, "Green", [0, 255, 0]),
    (3, "Blue", [0, 0, 255]),
    (4, "Cyan", [0, 255, 255]),
    (5, "Yellow", [255, 255, 0]),
    (6, "Magenta", [255, 0, 255]),
    (7, "White", [255, 255, 255]),
];

/// Colors of the 7 LEDs saved by the user.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Palette {
    pub name: String,
    pub colors: [[u8; 3]; LEDS],
}

/// The effect the original calls "Rainbow": it stands still and every LED has its own color.
pub const ZONES: usize = 5;
pub const LEDS: usize = 7;

/// Color at `t` (0..=1) of a gradient through `stops`.
pub fn gradient(stops: &[[u8; 3]], t: f32) -> [u8; 3] {
    let x = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (x as usize).min(stops.len().saturating_sub(2));
    let (a, b) = (stops[i], stops[(i + 1).min(stops.len() - 1)]);
    std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * (x - i as f32)).round() as u8)
}

pub const PALETTES: &[(&str, &[[u8; 3]])] = &[
    ("Rainbow", &[[255, 0, 0], [255, 160, 0], [0, 255, 0], [0, 200, 255], [0, 0, 255], [200, 0, 255]]),
    ("Fire", &[[255, 200, 0], [255, 70, 0], [255, 0, 0]]),
    ("Ocean", &[[0, 255, 200], [0, 110, 255], [0, 0, 255]]),
    ("Sunset", &[[255, 150, 0], [255, 0, 90], [110, 0, 255]]),
    ("Forest", &[[190, 255, 0], [0, 255, 0], [0, 130, 60]]),
    ("Neon", &[[255, 0, 200], [120, 0, 255], [0, 255, 255]]),
    ("Ice", &[[255, 255, 255], [120, 220, 255], [0, 90, 255]]),
    ("Lava", &[[255, 0, 0], [90, 0, 0], [255, 90, 0]]),
    ("Toxic", &[[170, 255, 0], [0, 255, 60], [120, 0, 200]]),
    ("Cyberpunk", &[[255, 230, 0], [255, 0, 130], [0, 220, 255]]),
    ("Aurora", &[[0, 255, 130], [0, 200, 255], [150, 0, 255]]),
    ("Candy", &[[255, 90, 170], [255, 255, 255], [90, 200, 255]]),
    ("Brasil", &[[0, 200, 60], [255, 220, 0], [0, 60, 255]]),
    ("Gold", &[[255, 230, 120], [255, 160, 0], [150, 70, 0]]),
    ("Police", &[[255, 0, 0], [255, 255, 255], [0, 0, 255]]),
];

/// DPI values the sensor accepts, in firmware order.
#[allow(non_snake_case)]
pub fn DPI_STEPS() -> &'static [u32] {
    static STEPS: std::sync::LazyLock<Vec<u32>> =
        std::sync::LazyLock::new(|| (200..=5000).step_by(100).chain((5500..=10000).step_by(500)).collect());
    &STEPS
}

/// Position of the closest supported value.
pub fn dpi_position(dpi: u32) -> usize {
    let s = DPI_STEPS();
    (0..s.len()).min_by_key(|&i| s[i].abs_diff(dpi)).unwrap()
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum LoopMode {
    Times,
    UntilReleased,
    UntilAnyKey,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct MacroEvent {
    pub code: u8,
    pub down: bool,
    /// Pause after this event.
    pub delay_ms: u32,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Macro {
    pub id: u32,
    pub name: String,
    pub mode: LoopMode,
    pub count: u16,
    pub events: Vec<MacroEvent>,
}
