//! Runs in the background and listens to the mouse: shows the DPI on the screen
//! and starts the programs assigned to buttons. It never writes to the mouse.
use crate::{config::{self, Config}, device, model::*, protocol::RUN_KEYS};
use std::{fs::File, io::Read, path::PathBuf, process::{Command, Stdio}, thread::sleep, time::Duration};

#[derive(PartialEq, Debug)]
pub enum Event {
    /// A key of the mouse's own keyboard interface went down.
    Key(u8),
    /// Now at the n-th enabled DPI level (1-based).
    Dpi(usize),
}

#[derive(Default)]
struct Decoder {
    down: Vec<u8>,
}

impl Decoder {
    fn feed(&mut self, report: &[u8]) -> Vec<Event> {
        match report {
            // Keyboard: modifiers, then the pressed keys.
            [1, _, keys @ ..] => {
                let now: Vec<u8> = keys.iter().copied().filter(|k| *k != 0).collect();
                let new = now.iter().filter(|k| !self.down.contains(k)).map(|k| Event::Key(*k)).collect();
                self.down = now;
                new
            }
            // Notice: mode, level.
            [7, _, level, ..] if level & 0xf != 0 => vec![Event::Dpi((level & 0xf) as usize)],
            _ => vec![],
        }
    }
}

/// (DPI, level, enabled levels)
fn dpi_at(p: &Profile, nth: usize) -> Option<(u32, usize, usize)> {
    let on: Vec<u32> = p.dpi.iter().filter(|d| d.on).map(|d| d.dpi).collect();
    Some((*on.get(nth.checked_sub(1)?)?, nth, on.len()))
}

/// Command of the button that sends `key`.
fn command_for(cfg: &Config, key: u8) -> Option<&str> {
    let button = RUN_KEYS.iter().position(|k| *k == key)?;
    let Action::Run(id) = cfg.in_mouse().buttons[button] else { return None };
    cfg.commands.iter().find(|c| c.id == id).map(|c| c.command.as_str())
}

/// Starts a command apart from this process, with the session's environment.
/// KillMode: what the command leaves running must survive its end.
pub fn launch(command: &str) -> Result<(), String> {
    let out = Command::new("systemd-run")
        .args(["--user", "--collect", "--quiet", "--property=KillMode=process", "--", "sh", "-c", command])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("systemd-run: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn show_dpi(dpi: u32, level: usize, levels: usize) {
    let _ = Command::new("notify-send")
        .args(["-a", "Trust GXT 165", "-i", "gxt165", "-t", "1200", "-e"])
        // Both make the next notice replace this one, depending on the notification program.
        .args(["-h", "string:x-dunst-stack-tag:gxt165", "-h", "string:x-canonical-private-synchronous:gxt165"])
        .args([format!("DPI {dpi}"), format!("Level {level} of {levels}")])
        .status();
}

fn handle(event: Event) {
    // Read again each time: "Apply" may have changed it.
    let Ok(cfg) = Config::read(&config::path()) else { return };
    match event {
        Event::Dpi(n) => {
            if cfg.dpi_notice
                && let Some((dpi, level, levels)) = dpi_at(cfg.in_mouse(), n)
            {
                show_dpi(dpi, level, levels);
            }
        }
        Event::Key(key) => {
            if let Some(command) = command_for(&cfg, key)
                && let Err(e) = launch(command)
            {
                eprintln!("{command}: {e}");
            }
        }
    }
}

fn lock_file() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    dir.join("gxt165.lock")
}

pub fn is_running() -> bool {
    File::open(lock_file()).is_ok_and(|f| f.try_lock_shared().is_err())
}

/// `debug` prints every report instead of acting on it.
pub fn run(debug: bool) -> Result<(), String> {
    let lock = File::create(lock_file()).map_err(|e| e.to_string())?;
    if !debug && lock.try_lock().is_err() {
        return Err("already running".into());
    }
    loop {
        if let Some(mut mouse) = device::find().and_then(|p| File::open(p).ok()) {
            let mut decoder = Decoder::default();
            let mut buf = [0; 64];
            // Ends when the mouse is unplugged.
            while let Ok(n @ 1..) = mouse.read(&mut buf) {
                if debug {
                    println!("{:02x?} {:?}", &buf[..n], decoder.feed(&buf[..n]));
                } else {
                    decoder.feed(&buf[..n]).into_iter().for_each(handle);
                }
            }
        }
        sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports() {
        let mut d = Decoder::default();
        assert_eq!(d.feed(&[1, 0, 0x68, 0, 0, 0, 0, 0]), [Event::Key(0x68)]);
        // Held, then another one, then released.
        assert_eq!(d.feed(&[1, 0, 0x68, 0x69, 0, 0, 0, 0]), [Event::Key(0x69)]);
        assert_eq!(d.feed(&[1, 0, 0, 0, 0, 0, 0, 0]), []);
        assert_eq!(d.feed(&[1, 0, 0x68, 0, 0, 0, 0, 0]), [Event::Key(0x68)]);
        assert_eq!(d.feed(&[7, 1, 0x02, 0, 0]), [Event::Dpi(2)]);
        assert_eq!(d.feed(&[7, 1, 0, 0, 0]), []);
        assert_eq!(d.feed(&[2, 0, 0, 1]), []);
    }

    /// Starts a real command: cargo test launch_for_real -- --ignored
    #[test]
    #[ignore]
    fn launch_for_real() {
        let f = std::env::temp_dir().join(format!("gxt165-launch-{}", std::process::id()));
        // What stays in the background has to outlive the shell.
        launch(&format!("(sleep 1; echo \"$WAYLAND_DISPLAY\" > '{}') &", f.display())).unwrap();
        sleep(Duration::from_secs(2));
        assert!(std::fs::read_to_string(&f).unwrap().contains("wayland"));
        std::fs::remove_file(f).unwrap();
    }

    #[test]
    fn dpi_counts_enabled_levels_only() {
        let mut p = Profile::default();
        p.dpi[0].on = false;
        assert_eq!(dpi_at(&p, 1), Some((1600, 1, 5)));
        assert_eq!(dpi_at(&p, 5), Some((5000, 5, 5)));
        assert_eq!(dpi_at(&p, 6), None);
    }

    #[test]
    fn command_comes_from_what_the_mouse_has() {
        let mut c = Config::default();
        c.commands.push(Launch { id: 3, name: "x".into(), command: "true".into() });
        c.profiles[0].buttons[4] = Action::Run(3);
        assert_eq!(command_for(&c, RUN_KEYS[4]), Some("true"));
        assert_eq!(command_for(&c, RUN_KEYS[3]), None);
        // Another profile was applied last.
        c.applied = Some(Profile::default());
        assert_eq!(command_for(&c, RUN_KEYS[4]), None);
    }
}
