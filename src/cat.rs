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

/// CAT command set of the transceiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// Yaesu text commands (FTX-1, FTDX10, FTDX101, FT-991A, FT-710 …).
    Yaesu,
    /// Icom CI-V with the radio's address (IC-7300 = 0x94).
    Icom(u8),
}

/// Default CI-V addresses tried when probing: IC-7300, IC-705, IC-7610,
/// IC-7100, IC-9700, IC-7200, IC-7600, IC-7410, IC-7850/7851, IC-7000.
const CIV_ADDRESSES: [u8; 10] = [0x94, 0xA4, 0x98, 0x88, 0xA2, 0x76, 0x7A, 0x80, 0x8E, 0x70];
/// Address of the controller (us) on the CI-V bus.
const CIV_CONTROLLER: u8 = 0xE0;

pub struct Cat {
    port: std::fs::File,
    proto: Protocol,
    timeout: Duration,
}

impl Cat {
    pub fn open(path: &str, baud: u32, proto: Protocol) -> Option<Cat> {
        // Raw mode, reads return after at most 0.1 s.
        let ok = Command::new("stty")
            .args(["-F", path, &baud.to_string(), "raw", "-echo", "-hupcl", "-crtscts", "min", "0", "time", "1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return None;
        }
        let port = std::fs::OpenOptions::new().read(true).write(true).open(path).ok()?;
        drop_dtr_rts(&port);
        Some(Cat { port, proto, timeout: Duration::from_millis(600) })
    }

    /// Write `cmd` and read until `done(bytes)` or the timeout.
    fn exchange(&mut self, cmd: &[u8], done: impl Fn(&[u8]) -> bool) -> Vec<u8> {
        if self.port.write_all(cmd).is_err() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut buf = [0u8; 256];
        let t0 = Instant::now();
        while !done(&out) && t0.elapsed() < self.timeout {
            match self.port.read(&mut buf) {
                Ok(0) => {}
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
        out
    }

    /// Read dial frequency, mode and CW pitch.
    pub fn poll(&mut self) -> Option<RigState> {
        match self.proto {
            Protocol::Yaesu => self.poll_yaesu(),
            Protocol::Icom(addr) => self.poll_icom(addr),
        }
    }

    /// Yaesu: "FA;MD0;KP;".
    fn poll_yaesu(&mut self) -> Option<RigState> {
        let r = self.exchange(b"FA;MD0;KP;", |o| o.iter().filter(|&&b| b == b';').count() >= 3);
        parse_yaesu(&String::from_utf8_lossy(&r))
    }

    /// One CI-V command; returns the data bytes of the radio's reply to it.
    fn civ(&mut self, addr: u8, cmd: &[u8]) -> Option<Vec<u8>> {
        let mut frame = vec![0xFE, 0xFE, addr, CIV_CONTROLLER];
        frame.extend_from_slice(cmd);
        frame.push(0xFD);
        let want = cmd.to_vec();
        let reply = move |o: &[u8]| civ_reply(o, addr, &want).is_some();
        let r = self.exchange(&frame, reply);
        civ_reply(&r, addr, cmd)
    }

    /// Icom: read frequency (03), mode (04) and CW pitch (14 09).
    fn poll_icom(&mut self, addr: u8) -> Option<RigState> {
        let f = self.civ(addr, &[0x03])?;
        let dial_hz = bcd_le(&f)? as f64;
        let mode = match self.civ(addr, &[0x04]).and_then(|m| m.first().copied()) {
            Some(0x00) => Sideband::Lsb,
            Some(0x03) => Sideband::Cwu,
            Some(0x07) => Sideband::Cwl,
            Some(0x08) => Sideband::Lsb, // RTTY-R
            _ => Sideband::Usb,
        };
        let pitch_hz = self
            .civ(addr, &[0x14, 0x09])
            .filter(|p| p.len() >= 2)
            .and_then(|p| bcd_be(&p[..2]))
            // 0..=255 maps to 300..=900 Hz
            .map(|level| 300.0 + level.min(255) as f64 * 600.0 / 255.0)
            .unwrap_or(600.0);
        Some(RigState { dial_hz, mode, pitch_hz })
    }
}

/// Lower DTR and RTS right after opening, so a port that keys the
/// transmitter on one of these lines does not stay in transmit.
#[cfg(unix)]
fn drop_dtr_rts(port: &std::fs::File) {
    use std::os::fd::AsRawFd;
    let bits: libc::c_int = libc::TIOCM_DTR | libc::TIOCM_RTS;
    // Fails harmlessly on devices without modem lines (e.g. pseudo-terminals).
    unsafe {
        libc::ioctl(port.as_raw_fd(), libc::TIOCMBIC, &bits);
    }
}

/// CAT is not supported on Windows (serial ports are set up with `stty`);
/// this keeps the program building there for the other sources.
#[cfg(not(unix))]
fn drop_dtr_rts(_port: &std::fs::File) {}

fn parse_yaesu(r: &str) -> Option<RigState> {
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

/// Find the radio's reply to `cmd` among CI-V frames in `buf` (skipping the
/// echo of our own command) and return its data bytes.
fn civ_reply(buf: &[u8], addr: u8, cmd: &[u8]) -> Option<Vec<u8>> {
    let mut i = 0;
    while i + 1 < buf.len() {
        if buf[i] == 0xFE && buf[i + 1] == 0xFE {
            let mut j = i + 2;
            while j < buf.len() && buf[j] == 0xFE {
                j += 1; // extra preamble bytes
            }
            let end = buf[j..].iter().position(|&b| b == 0xFD)? + j;
            let body = &buf[j..end];
            if body.len() >= 2 + cmd.len()
                && body[0] == CIV_CONTROLLER
                && body[1] == addr
                && body[2..2 + cmd.len()] == *cmd
            {
                return Some(body[2 + cmd.len()..].to_vec());
            }
            i = end + 1;
        } else {
            i += 1;
        }
    }
    None
}

/// Little-endian packed BCD (CI-V frequency: 1 Hz digits first).
fn bcd_le(b: &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for &x in b.iter().rev() {
        let (h, l) = (x >> 4, x & 0x0F);
        if h > 9 || l > 9 {
            return None;
        }
        v = v * 100 + (h * 10 + l) as u64;
    }
    Some(v)
}

/// Big-endian packed BCD (CI-V levels: "0128" = 128).
fn bcd_be(b: &[u8]) -> Option<u64> {
    bcd_le(&b.iter().rev().copied().collect::<Vec<_>>())
}

/// Connect to the CAT port. `port`: "none" disables CAT, "auto" probes USB
/// serial ports of known transceiver interfaces (Yaesu, Icom, Silicon Labs
/// CP210x, FTDI, CH340). `proto`: "auto", "yaesu", "icom" or a CI-V address
/// in hex ("94"). Baud rates are tried from `baud`, then the usual CAT rates.
/// Returns the connection and a description of where it answered.
///
/// Only the first interface of a multi-port bridge is probed automatically:
/// on Yaesu radios that is the "Enhanced" CAT port, while the second
/// ("Standard") port may have PTT/keying on RTS/DTR.
pub fn connect(port: &str, baud: u32, proto: &str) -> Option<(Cat, String)> {
    let ports: Vec<String> = match port {
        "none" | "" => return None,
        "auto" => {
            let mut c: Vec<String> = std::fs::read_dir("/dev/serial/by-id")
                .ok()?
                .flatten()
                .map(|e| e.path().display().to_string())
                .filter(|p| {
                    let l = p.to_lowercase();
                    let known = ["cp210", "yaesu", "icom", "ic-", "ftdi", "ch340"].iter().any(|k| l.contains(k));
                    let first_if = !l.contains("-if") || l.contains("-if00");
                    known && first_if
                })
                .collect();
            c.sort();
            c
        }
        p => vec![p.to_string()],
    };
    let protos: Vec<Protocol> = match proto.to_lowercase().as_str() {
        "yaesu" => vec![Protocol::Yaesu],
        "icom" => CIV_ADDRESSES.iter().map(|&a| Protocol::Icom(a)).collect(),
        "auto" | "" => std::iter::once(Protocol::Yaesu)
            .chain(CIV_ADDRESSES.iter().map(|&a| Protocol::Icom(a)))
            .collect(),
        hex => vec![Protocol::Icom(u8::from_str_radix(hex.trim_start_matches("0x"), 16).ok()?)],
    };
    let mut rates = vec![baud];
    for r in [38400, 115200, 4800, 9600, 19200] {
        if !rates.contains(&r) {
            rates.push(r);
        }
    }
    for p in &ports {
        for &r in &rates {
            for &pr in &protos {
                let Some(mut c) = Cat::open(p, r, pr) else { continue };
                c.timeout = Duration::from_millis(250);
                if c.poll().is_some() {
                    c.timeout = Duration::from_millis(600);
                    let what = match pr {
                        Protocol::Yaesu => "Yaesu".to_string(),
                        Protocol::Icom(a) => format!("Icom CI-V {a:02X}h"),
                    };
                    return Some((c, format!("{p} @ {r} ({what})")));
                }
            }
        }
    }
    None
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

    #[test]
    fn civ_frames() {
        // Echo of our command, then the reply: 7.012345 MHz.
        let buf = [
            0xFE, 0xFE, 0x94, 0xE0, 0x03, 0xFD, //
            0xFE, 0xFE, 0xE0, 0x94, 0x03, 0x45, 0x23, 0x01, 0x07, 0x00, 0xFD,
        ];
        let d = civ_reply(&buf, 0x94, &[0x03]).unwrap();
        assert_eq!(bcd_le(&d), Some(7_012_345));
        // Pitch level 0128 → about 600 Hz; other address ignored.
        let buf = [0xFE, 0xFE, 0xE0, 0x94, 0x14, 0x09, 0x01, 0x28, 0xFD];
        assert_eq!(bcd_be(&civ_reply(&buf, 0x94, &[0x14, 0x09]).unwrap()), Some(128));
        assert!(civ_reply(&buf, 0xA4, &[0x14, 0x09]).is_none());
    }

    #[test]
    fn yaesu_reply() {
        let s = parse_yaesu("FA007008740;MD07;KP20;").unwrap();
        assert_eq!(s.dial_hz, 7_008_740.0);
        assert_eq!(s.mode, Sideband::Cwl);
        assert_eq!(s.pitch_hz, 500.0);
    }
}
