//! Audio from a transceiver: Yaesu CAT (dial frequency, mode, CW pitch) and
//! the mapping from audio tones to RF frequencies.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Audio sample rate requested from the sound card.
pub const AUDIO_RATE: f64 = 48_000.0;
/// Width of the decoded audio slice (Hz).
pub const AUDIO_SPAN: f64 = 3_000.0;
/// Audio frequency that becomes the centre of the decoded slice (Hz).
const AUDIO_CENTER: f64 = 1_600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Sideband {
    Usb,
    Lsb,
    /// CW, upper side (Yaesu CW-U / plain CW)
    Cwu,
    /// CW, lower side (Yaesu CW-L / CW-R)
    Cwl,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigState {
    pub dial_hz: f64,
    pub mode: Sideband,
    pub pitch_hz: f64,
}

impl RigState {
    /// (RF frequency of audio 0 Hz, centre of the decoded band). The engine
    /// treats the real audio as baseband around the first value; LSB uses the
    /// negative-frequency image, so the band centre lies below it.
    pub fn plan(&self) -> (f64, f64) {
        match self.mode {
            Sideband::Usb => (self.dial_hz, self.dial_hz + AUDIO_CENTER),
            Sideband::Lsb => (self.dial_hz, self.dial_hz - AUDIO_CENTER),
            // On CW the dial shows the frequency of a signal heard at the pitch.
            Sideband::Cwu => {
                let c = self.dial_hz - self.pitch_hz;
                (c, c + AUDIO_CENTER)
            }
            Sideband::Cwl => {
                let c = self.dial_hz + self.pitch_hz;
                (c, c - AUDIO_CENTER)
            }
        }
    }

    pub fn describe(&self) -> String {
        let m = match self.mode {
            Sideband::Usb => "USB",
            Sideband::Lsb => "LSB",
            Sideband::Cwu => "CW-U",
            Sideband::Cwl => "CW-L",
        };
        format!("{:.2} kHz {m}", self.dial_hz / 1e3)
    }
}

/// Pick the capture device: "auto" chooses the first USB sound card.
pub fn resolve_audio_device(dev: &str) -> String {
    if dev != "auto" {
        return dev.to_string();
    }
    let out = Command::new("arecord")
        .arg("-l")
        .env("LC_ALL", "C")
        .stderr(Stdio::null())
        .output();
    if let Ok(o) = out {
        let text = String::from_utf8_lossy(&o.stdout);
        // "card 1: Device [USB Audio Device], device 0: USB Audio [USB Audio]"
        for l in text.lines() {
            if !l.starts_with("card ") || !l.to_lowercase().contains("usb") {
                continue;
            }
            let name = l.split(':').nth(1).and_then(|s| s.split_whitespace().next());
            let devn = l
                .split("device ")
                .nth(1)
                .and_then(|s| s.split(':').next())
                .and_then(|s| s.trim().parse::<u32>().ok());
            if let (Some(name), Some(d)) = (name, devn) {
                return format!("plughw:CARD={name},DEV={d}");
            }
        }
    }
    "default".to_string()
}

pub struct Cat {
    port: std::fs::File,
}

impl Cat {
    pub fn open(path: &str, baud: u32) -> Option<Cat> {
        // Raw mode, reads return after at most 0.2 s.
        let ok = Command::new("stty")
            .args(["-F", path, &baud.to_string(), "raw", "-echo", "-hupcl", "min", "0", "time", "2"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return None;
        }
        let port = std::fs::OpenOptions::new().read(true).write(true).open(path).ok()?;
        Some(Cat { port })
    }

    fn query(&mut self, cmd: &str) -> String {
        if self.port.write_all(cmd.as_bytes()).is_err() {
            return String::new();
        }
        let want = cmd.matches(';').count();
        let mut out = Vec::new();
        let mut buf = [0u8; 256];
        let t0 = Instant::now();
        while out.iter().filter(|&&b| b == b';').count() < want && t0.elapsed() < Duration::from_millis(600) {
            match self.port.read(&mut buf) {
                Ok(0) => {}
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// Read dial frequency, mode and CW pitch (Yaesu "FA;MD0;KP;").
    pub fn poll(&mut self) -> Option<RigState> {
        let r = self.query("FA;MD0;KP;");
        let mut dial = None;
        let mut mode = Sideband::Usb;
        let mut pitch = 600.0;
        for part in r.split(';') {
            if let Some(v) = part.strip_prefix("FA") {
                dial = v.parse::<u64>().ok().map(|f| f as f64);
            } else if let Some(v) = part.strip_prefix("MD0") {
                mode = match v {
                    "1" | "6" | "8" => Sideband::Lsb,
                    "3" => Sideband::Cwu,
                    "7" => Sideband::Cwl,
                    _ => Sideband::Usb,
                };
            } else if let Some(v) = part.strip_prefix("KP")
                && let Ok(n) = v.parse::<u32>()
            {
                pitch = 300.0 + 10.0 * n as f64;
            }
        }
        dial.map(|dial_hz| RigState { dial_hz, mode, pitch_hz: pitch })
    }
}

/// Resolve the CAT port: "none" disables CAT, "auto" probes USB serial ports
/// of known transceiver interfaces (Yaesu, Silicon Labs CP210x, FTDI, CH340)
/// at the given baud rate and then at the usual CAT rates. Returns the port
/// and the baud rate it answered at.
///
/// Only the first interface of a multi-port bridge is tried: on Yaesu radios
/// (FTX-1, FTDX10, FT-991A, FT-710 …) that is the "Enhanced" CAT port, while
/// the second ("Standard") port may have PTT/keying on RTS/DTR, so it is
/// never opened automatically.
pub fn resolve_cat(port: &str, baud: u32) -> Option<(String, u32)> {
    match port {
        "none" | "" => None,
        "auto" => {
            let mut cands: Vec<String> = std::fs::read_dir("/dev/serial/by-id")
                .ok()?
                .flatten()
                .map(|e| e.path().display().to_string())
                .filter(|p| {
                    let l = p.to_lowercase();
                    let known = l.contains("cp210") || l.contains("yaesu") || l.contains("ftdi") || l.contains("ch340");
                    let first_if = !l.contains("-if") || l.contains("-if00");
                    known && first_if
                })
                .collect();
            cands.sort();
            let mut rates = vec![baud];
            for r in [38400, 4800, 9600, 19200, 115200] {
                if !rates.contains(&r) {
                    rates.push(r);
                }
            }
            for p in &cands {
                for &r in &rates {
                    if Cat::open(p, r).and_then(|mut c| c.poll()).is_some() {
                        return Some((p.clone(), r));
                    }
                }
            }
            None
        }
        p => Some((p.to_string(), baud)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_maps_tones() {
        // USB: a 1600 Hz tone is at dial + 1600.
        let s = RigState { dial_hz: 7_000_000.0, mode: Sideband::Usb, pitch_hz: 500.0 };
        assert_eq!(s.plan(), (7_000_000.0, 7_001_600.0));
        // LSB: band lies below the dial.
        let s = RigState { mode: Sideband::Lsb, ..s };
        assert_eq!(s.plan(), (7_000_000.0, 6_998_400.0));
        // CW-U: a tone at the pitch is exactly on the dial frequency.
        let s = RigState { mode: Sideband::Cwu, ..s };
        let (c, _) = s.plan();
        assert_eq!(c + 500.0, 7_000_000.0);
    }
}
