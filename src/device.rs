//! Talks to the mouse through hidraw. Nothing here runs unless "Apply" or "Restore" is used.
use crate::model::{Macro, Profile};
use crate::protocol::*;
use std::{fs, io, os::fd::AsRawFd, path::PathBuf, thread::sleep, time::Duration};

const VENDOR: u32 = 0x145f;
const PRODUCT: u32 = 0x0276;

pub trait Transport {
    /// Reads a feature report; returns `len` data bytes, without the id.
    fn get(&mut self, id: u8, len: usize) -> io::Result<Vec<u8>>;
    fn set(&mut self, id: u8, data: &[u8]) -> io::Result<()>;
}

/// The hidraw node of the configuration interface (the other one is the plain mouse).
pub fn find() -> Option<PathBuf> {
    let id = format!("HID_ID=0003:{VENDOR:08X}:{PRODUCT:08X}");
    for e in fs::read_dir("/sys/class/hidraw").ok()?.flatten() {
        let dev = e.path().join("device");
        let matches = fs::read_to_string(dev.join("uevent")).is_ok_and(|u| u.lines().any(|l| l == id));
        let desc = fs::read(dev.join("report_descriptor")).unwrap_or_default();
        let has = |report: u8| desc.windows(2).any(|w| w == [0x85, report]);
        if matches && has(4) && has(6) && has(8) {
            return Some(PathBuf::from("/dev").join(e.file_name()));
        }
    }
    None
}

pub struct Hidraw(fs::File);

impl Hidraw {
    pub fn open() -> Result<Self, String> {
        let path = find().ok_or("Device is disconnected.\n\nThe GXT 165 was not found. Check the USB cable.")?;
        match fs::OpenOptions::new().read(true).write(true).open(&path) {
            Ok(f) => Ok(Hidraw(f)),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Err(format!(
                "No permission to open {}.\n\nRun ./install.sh once to add the udev rule, then unplug and plug the mouse again.",
                path.display()
            )),
            Err(e) => Err(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// _IOC(READ|WRITE, 'H', nr, len): 6 = HIDIOCSFEATURE, 7 = HIDIOCGFEATURE.
    fn ioctl(&self, nr: u64, buf: &mut [u8]) -> io::Result<usize> {
        let req = 3u64 << 30 | (buf.len() as u64) << 16 | (b'H' as u64) << 8 | nr;
        // SAFETY: the request encodes the length of `buf`, which outlives the call.
        let n = unsafe { libc::ioctl(self.0.as_raw_fd(), req as _, buf.as_mut_ptr()) };
        if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
    }
}

impl Transport for Hidraw {
    fn get(&mut self, id: u8, len: usize) -> io::Result<Vec<u8>> {
        let mut buf = vec![0; len + 1];
        buf[0] = id;
        let n = self.ioctl(7, &mut buf)?;
        if n != len + 1 || buf[0] != id {
            return Err(io::Error::other(format!("unexpected answer ({n} bytes, id {})", buf[0])));
        }
        Ok(buf.split_off(1))
    }

    fn set(&mut self, id: u8, data: &[u8]) -> io::Result<()> {
        let mut buf = vec![id];
        buf.extend_from_slice(data);
        let n = self.ioctl(6, &mut buf)?;
        if n != buf.len() {
            return Err(io::Error::other(format!("only {n} of {} bytes sent", buf.len())));
        }
        Ok(())
    }
}

/// Stands in for the mouse with GXT165_DRY_RUN=1: prints instead of sending.
pub struct DryRun;

impl Transport for DryRun {
    fn get(&mut self, id: u8, len: usize) -> io::Result<Vec<u8>> {
        println!("GET {id} ({len} bytes)");
        let mut d = vec![0; len];
        if id == 4 {
            d[2] = 0xb0;
        }
        Ok(d)
    }

    fn set(&mut self, id: u8, data: &[u8]) -> io::Result<()> {
        print!("SET {id}:");
        data.iter().for_each(|b| print!(" {b:02x}"));
        println!();
        Ok(())
    }
}

/// Up to three tries, 200 ms apart, like the original.
fn retry<T>(what: &str, mut f: impl FnMut() -> io::Result<T>) -> Result<T, String> {
    let mut tries = 0;
    loop {
        match f() {
            Ok(v) => {
                sleep(Duration::from_millis(20));
                return Ok(v);
            }
            Err(e) if tries == 2 => return Err(format!("{what} failed: {e}")),
            Err(_) => tries += 1,
        }
        sleep(Duration::from_millis(200));
    }
}

/// Same order as the original. Reads come first, so a mouse that does not
/// answer as expected is never written to.
pub fn apply(t: &mut dyn Transport, p: &Profile, macros: &[Macro]) -> Result<(), String> {
    let cur4 = retry("Reading the settings", || t.get(4, R4_LEN))?;
    if !sensor_ok(&cur4) {
        return Err("This mouse reports a different sensor than the GXT 165. Nothing was sent.".into());
    }
    let cur8 = retry("Reading the polling rate", || t.get(8, R8_LEN))?;
    retry("Sending DPI and lighting", || t.set(4, &report4(&cur4, p)))?;
    retry("Sending the polling rate", || t.set(8, &report8(&cur8, p)))?;
    retry("Sending the buttons", || t.set(6, &report6(p, macros)))
}

/// Changes only the lighting, and returns the report as it was before.
pub fn apply_light(t: &mut dyn Transport, p: &Profile) -> Result<Vec<u8>, String> {
    let before = retry("Reading the settings", || t.get(4, R4_LEN))?;
    if !sensor_ok(&before) {
        return Err("This mouse reports a different sensor than the GXT 165. Nothing was sent.".into());
    }
    let mut d = before.clone();
    set_light(&mut d, p);
    retry("Sending the lighting", || t.set(4, &d))?;
    Ok(before)
}

/// Puts back a report read by [`apply_light`].
pub fn restore_light(t: &mut dyn Transport, before: &[u8]) -> Result<(), String> {
    retry("Restoring the lighting", || t.set(4, before))
}

pub fn dry_run() -> bool {
    std::env::var_os("GXT165_DRY_RUN").is_some()
}

pub fn connect(dry: bool) -> Result<Box<dyn Transport>, String> {
    if dry { Ok(Box::new(DryRun)) } else { Ok(Box::new(Hidraw::open()?)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        sensor: u8,
        fail: usize,
        sent: Vec<(u8, usize)>,
    }

    impl Transport for Fake {
        fn get(&mut self, id: u8, len: usize) -> io::Result<Vec<u8>> {
            let mut d = vec![0; len];
            if id == 4 {
                d[2] = self.sensor;
            }
            Ok(d)
        }
        fn set(&mut self, id: u8, data: &[u8]) -> io::Result<()> {
            if self.fail > 0 {
                self.fail -= 1;
                return Err(io::Error::other("busy"));
            }
            self.sent.push((id, data.len()));
            Ok(())
        }
    }

    #[test]
    fn sends_in_order_and_retries() {
        let mut f = Fake { sensor: 0xb0, fail: 2, sent: vec![] };
        apply(&mut f, &Profile::default(), &[]).unwrap();
        assert_eq!(f.sent, [(4, 58), (8, 8), (6, 1144)]);
    }

    #[test]
    fn light_only_keeps_the_rest() {
        let mut f = Fake { sensor: 0xb0, fail: 0, sent: vec![] };
        let before = apply_light(&mut f, &Profile::default()).unwrap();
        assert_eq!((before[2], f.sent.clone()), (0xb0, vec![(4, 58)]));
        let mut d: Vec<u8> = (0..58).collect();
        set_light(&mut d, &Profile::default());
        for i in (0..0x14).chain(0x2b..0x33).chain(0x34..58) {
            assert_eq!(d[i], i as u8);
        }
    }

    #[test]
    fn unknown_sensor_is_never_written() {
        let mut f = Fake { sensor: 0x50, fail: 0, sent: vec![] };
        assert!(apply(&mut f, &Profile::default(), &[]).is_err());
        assert!(apply_light(&mut f, &Profile::default()).is_err());
        assert!(f.sent.is_empty());
    }
}
