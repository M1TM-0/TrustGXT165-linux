//! Profiles and macros on disk: ~/.config/gxt165/config.json
use crate::{model::*, system::SystemParams};
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub profiles: Vec<Profile>,
    pub current: usize,
    pub macros: Vec<Macro>,
    /// Only present once the user has changed something in "Mouse Parameter".
    pub system: Option<SystemParams>,
    /// Where each LED is on the picture of the mouse, once the user has shown it.
    pub zones: Option<[[f32; 2]; LEDS]>,
    pub commands: Vec<Launch>,
    pub palettes: Vec<Palette>,
    /// Show the DPI on the screen when it changes.
    pub dpi_notice: bool,
    /// The profile the mouse has now, for the background service.
    pub applied: Option<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            profiles: vec![Profile::default()],
            current: 0,
            macros: vec![],
            system: None,
            zones: None,
            commands: vec![],
            palettes: vec![],
            dpi_notice: true,
            applied: None,
        }
    }
}

/// An exported profile carries the macros it uses.
#[derive(Serialize, Deserialize)]
struct Export {
    profile: Profile,
    macros: Vec<Macro>,
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    base.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("gxt165/config.json")
}

/// Writes next to the target first, so a crash never leaves half a file.
fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let err = |e: std::io::Error| format!("Could not save {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(err)?;
    }
    fs::write(&tmp, text).map_err(err)?;
    fs::rename(&tmp, path).map_err(err)
}

impl Config {
    fn parse(text: &str) -> Result<Self, serde_json::Error> {
        let mut c: Config = serde_json::from_str(text)?;
        if c.profiles.is_empty() {
            c.profiles.push(Profile::default());
        }
        c.current = c.current.min(c.profiles.len() - 1);
        c.profiles.iter_mut().chain(&mut c.applied).for_each(Profile::sanitize);
        Ok(c)
    }

    /// Only reads; for the background service.
    pub fn read(path: &Path) -> Result<Self, String> {
        Self::parse(&fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    pub fn in_mouse(&self) -> &Profile {
        self.applied.as_ref().unwrap_or(&self.profiles[self.current])
    }

    /// A broken file is set aside, not overwritten.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let Ok(text) = fs::read_to_string(path) else { return (Config::default(), None) };
        match Self::parse(&text) {
            Ok(c) => (c, None),
            Err(e) => {
                let bad = path.with_extension("json.bad");
                let _ = fs::rename(path, &bad);
                (Config::default(), Some(format!("The saved profiles could not be read ({e}).\n\nThe file was kept as {}.", bad.display())))
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        write_file(path, &serde_json::to_string_pretty(self).unwrap())
    }

    pub fn export(&self, to: &Path) -> Result<(), String> {
        let profile = self.profiles[self.current].clone();
        let used = crate::protocol::used_macros(&profile);
        let macros = self.macros.iter().filter(|m| used.contains(&m.id)).cloned().collect();
        write_file(to, &serde_json::to_string_pretty(&Export { profile, macros }).unwrap())
    }

    pub fn import(&mut self, from: &Path) -> Result<(), String> {
        let text = fs::read_to_string(from).map_err(|e| e.to_string())?;
        let Export { mut profile, macros } =
            serde_json::from_str(&text).map_err(|e| format!("This is not a GXT 165 profile: {e}"))?;
        // Imported macros get new ids, so they never replace existing ones.
        let mut ids = Vec::new();
        for mut m in macros {
            let new = self.next_macro_id();
            ids.push((m.id, new));
            m.id = new;
            self.macros.push(m);
        }
        for b in &mut profile.buttons {
            match b {
                Action::Macro(id) => *b = ids.iter().find(|x| x.0 == *id).map_or(Action::Disable, |x| Action::Macro(x.1)),
                // Commands do not travel with profiles: a file from someone else must not run anything.
                Action::Run(_) => *b = Action::Disable,
                _ => {}
            }
        }
        profile.sanitize();
        profile.name = self.free_name(&profile.name);
        self.profiles.push(profile);
        self.current = self.profiles.len() - 1;
        Ok(())
    }

    pub fn next_macro_id(&self) -> u32 {
        self.macros.iter().map(|m| m.id).max().unwrap_or(0) + 1
    }

    pub fn next_command_id(&self) -> u32 {
        self.commands.iter().map(|c| c.id).max().unwrap_or(0) + 1
    }

    pub fn free_name(&self, wanted: &str) -> String {
        let taken = |n: &str| self.profiles.iter().any(|p| p.name == n);
        if !wanted.is_empty() && !taken(wanted) {
            return wanted.into();
        }
        (1..).map(|i| format!("Profile{i}")).find(|n| !taken(n)).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_export_import() {
        let dir = std::env::temp_dir().join(format!("gxt165-test-{}", std::process::id()));
        let file = dir.join("config.json");
        let mut c = Config::default();
        c.macros.push(Macro { id: 1, name: "m".into(), mode: LoopMode::Times, count: 2, events: vec![MacroEvent { code: 4, down: true, delay_ms: 9 }] });
        c.profiles[0].buttons[3] = Action::Macro(1);
        c.commands.push(Launch { id: 1, name: "x".into(), command: "true".into() });
        c.profiles[0].buttons[4] = Action::Run(1);
        c.save(&file).unwrap();
        assert_eq!(Config::load(&file), (c.clone(), None));

        let ex = dir.join("p.json");
        c.export(&ex).unwrap();
        c.import(&ex).unwrap();
        assert_eq!((c.profiles.len(), c.current, c.macros.len()), (2, 1, 2));
        assert_eq!(c.profiles[1].buttons[3], Action::Macro(2));
        assert_eq!(c.profiles[1].buttons[4], Action::Disable);
        assert_eq!(c.profiles[1].name, "Profile2");

        fs::write(&file, "{ broken").unwrap();
        let (d, warning) = Config::load(&file);
        assert_eq!(d, Config::default());
        assert!(warning.is_some() && dir.join("config.json.bad").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
