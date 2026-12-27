//! "Mouse Parameter": desktop settings, not stored in the mouse.
//! On Windows they belong to the control panel; here to Hyprland and GSettings.
use serde::{Deserialize, Serialize};
use std::process::Command;

/// Name Hyprland gives the mouse, so other pointers are left alone.
const DEVICE: &str = "sinowealth-gxt-165-gaming-mouse";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SystemParams {
    /// 1..=20, 10 is neutral.
    pub sensitivity: u32,
    /// Pointer acceleration.
    pub precision: bool,
    /// 1..=20, 3 is normal speed.
    pub scroll: u32,
    /// 200..=900
    pub double_click_ms: u32,
}

impl Default for SystemParams {
    fn default() -> Self {
        SystemParams { sensitivity: 10, precision: true, scroll: 3, double_click_ms: 550 }
    }
}

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() { Ok(text) } else { Err(format!("{cmd}: {text}")) }
}

fn option(name: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&run("hyprctl", &["-j", "getoption", name]).ok()?).ok()
}

/// First keyboard layout of the desktop, such as "br".
pub fn keyboard_layout() -> Option<String> {
    let o = option("input:kb_layout")?;
    Some(o["str"].as_str()?.split(',').next()?.trim().to_string())
}

impl SystemParams {
    /// Current desktop values (only reads).
    pub fn current() -> Self {
        let mut p = SystemParams::default();
        if let Some(v) = option("input:sensitivity").and_then(|o| o["float"].as_f64()) {
            p.sensitivity = (10.0 + v * 10.0).round().clamp(1.0, 20.0) as u32;
        }
        if let Some(o) = option("input:accel_profile") {
            p.precision = o["str"] != "flat";
        }
        if let Some(v) = option("input:scroll_factor").and_then(|o| o["float"].as_f64()) {
            p.scroll = (v * 3.0).round().clamp(1.0, 20.0) as u32;
        }
        let ms = run("gsettings", &["get", "org.gnome.desktop.peripherals.mouse", "double-click"]);
        if let Some(ms) = ms.ok().and_then(|s| s.parse::<u32>().ok()) {
            p.double_click_ms = ms.clamp(200, 900);
        }
        p
    }

    fn pointer(&self) -> (f64, &'static str, f64) {
        (
            (self.sensitivity as f64 - 10.0) / 10.0,
            if self.precision { "adaptive" } else { "flat" },
            self.scroll as f64 / 3.0,
        )
    }

    /// Takes effect at once, until Hyprland reloads its configuration.
    pub fn apply_pointer(&self) -> Result<(), String> {
        let (sens, accel, scroll) = self.pointer();
        let lua = format!(
            "hl.device({{ name = \"{DEVICE}\", sensitivity = {sens:.2}, accel_profile = \"{accel}\", scroll_factor = {scroll:.3} }})"
        );
        if run("hyprctl", &["eval", &lua]).is_ok_and(|o| o == "ok") {
            return Ok(());
        }
        // Hyprland with the older hyprlang configuration.
        for (key, value) in [
            ("sensitivity", format!("{sens:.2}")),
            ("accel_profile", accel.to_string()),
            ("scroll_factor", format!("{scroll:.3}")),
        ] {
            let out = run("hyprctl", &["keyword", &format!("device[{DEVICE}]:{key}"), &value])?;
            if out != "ok" {
                return Err(format!("Hyprland refused {key}: {out}"));
            }
        }
        Ok(())
    }

    pub fn apply_double_click(&self) -> Result<(), String> {
        let ms = self.double_click_ms.to_string();
        run("gsettings", &["set", "org.gnome.desktop.peripherals.mouse", "double-click", &ms]).map(|_| ())
    }
}
