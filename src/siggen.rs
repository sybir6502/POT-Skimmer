//! Synthetic test-signal generator: several CW stations plus white noise.

use crate::morse;
use crate::source::SampleFormat;
use anyhow::Result;
use std::f64::consts::PI;
use std::io::Write;

pub struct Station {
    pub freq_hz: f64,
    pub wpm: f64,
    /// SNR in a 50 Hz bandwidth.
    pub snr_db: f64,
    pub text: &'static str,
    /// Relative timing jitter (hand keying), e.g. 0.1.
    pub jitter: f64,
    /// Slow fading depth in dB (0 = none).
    pub qsb_db: f64,
}

pub fn default_stations() -> Vec<Station> {
    let s = |freq_khz: f64, wpm, snr_db, text, jitter, qsb_db| Station {
        freq_hz: freq_khz * 1000.0,
        wpm,
        snr_db,
        text,
        jitter,
        qsb_db,
    };
    vec![
        s(7005.00, 22.0, 20.0, "CQ CQ DE SP5ABC SP5ABC K", 0.0, 0.0),
        s(7010.30, 32.0, 15.0, "CQ TEST DL1XYZ DL1XYZ TEST", 0.0, 0.0),
        s(7015.70, 28.0, 12.0, "TU 5NN 15 OK1RR TEST", 0.0, 0.0),
        s(7021.20, 18.0, 10.0, "CQ CQ DE G4ABC G4ABC K", 0.08, 0.0),
        s(7024.05, 40.0, 25.0, "VVV DE 9A1A 9A1A TEST", 0.0, 0.0),
        s(7030.60, 25.0, 8.0, "CQ CQ DE JA1XYZ JA1XYZ PSE K", 0.0, 6.0),
        s(7031.00, 16.0, 18.0, "CQ DE R3ABC R3ABC R3ABC K", 0.05, 0.0),
        s(7040.00, 35.0, 10.0, "CQ W1AW W1AW TEST", 0.0, 0.0),
    ]
}

struct Rng(u64);
impl Rng {
    fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn gauss(&mut self) -> (f64, f64) {
        let u1 = self.next_f64().max(1e-300);
        let u2 = self.next_f64();
        let r = (-2.0 * u1.ln()).sqrt();
        (r * (2.0 * PI * u2).cos(), r * (2.0 * PI * u2).sin())
    }
}

/// Key-down intervals (seconds) for a station over `seconds`.
fn keying(st: &Station, seconds: f64, rng: &mut Rng) -> Vec<(f64, f64)> {
    let dot = 1.2 / st.wpm;
    let dash_ratio = 3.0 + st.jitter * 4.0 * (rng.next_f64() - 0.5);
    let j = |d: f64, rng: &mut Rng| d * (1.0 + st.jitter * rng.gauss().0).max(0.3);
    let mut out = Vec::new();
    let mut t = rng.next_f64() * 2.0;
    while t < seconds {
        for word in st.text.split_whitespace() {
            for (ci, ch) in word.chars().enumerate() {
                if ci > 0 {
                    t += j(3.0 * dot, rng) - dot;
                }
                let code = morse::encode(ch).unwrap_or("");
                for (ei, e) in code.chars().enumerate() {
                    if ei > 0 {
                        t += j(dot, rng);
                    }
                    let len = if e == '-' { j(dash_ratio * dot, rng) } else { j(dot, rng) };
                    out.push((t, t + len));
                    t += len;
                }
                t += dot;
            }
            t += j(7.0 * dot, rng) - dot;
        }
        t += 1.5 + rng.next_f64() * 2.0; // pause between transmissions
    }
    out
}

pub fn generate(
    out: &mut dyn Write,
    stations: &[Station],
    rate: f64,
    center_hz: f64,
    seconds: f64,
    noise_rms: f64,
    format: SampleFormat,
    seed: u64,
) -> Result<()> {
    let mut rng = Rng(seed | 1);
    let sigma = noise_rms / std::f64::consts::SQRT_2; // per component
    let n0 = 2.0 * sigma * sigma / rate;
    struct St {
        amp: f64,
        w: f64,
        phase: f64,
        marks: Vec<(f64, f64)>,
        idx: usize,
        qsb_db: f64,
        qsb_f: f64,
    }
    let mut sts: Vec<St> = stations
        .iter()
        .map(|s| {
            let snr = 10f64.powf(s.snr_db / 10.0);
            St {
                amp: (snr * n0 * 50.0).sqrt(),
                w: 2.0 * PI * (s.freq_hz - center_hz) / rate,
                phase: 0.0,
                marks: keying(s, seconds, &mut rng),
                idx: 0,
                qsb_db: s.qsb_db,
                qsb_f: 0.1 + 0.05 * rng.next_f64(),
            }
        })
        .collect();
    let total = (seconds * rate) as usize;
    let rise = 0.004;
    let chunk = 65536;
    let mut bytes: Vec<u8> = Vec::with_capacity(chunk * 8);
    let mut i = 0usize;
    while i < total {
        bytes.clear();
        let end = (i + chunk).min(total);
        for k in i..end {
            let t = k as f64 / rate;
            let (mut re, mut im) = rng.gauss();
            re *= sigma;
            im *= sigma;
            for s in sts.iter_mut() {
                while s.idx < s.marks.len() && s.marks[s.idx].1 + rise < t {
                    s.idx += 1;
                }
                s.phase += s.w;
                if s.idx < s.marks.len() {
                    let (a, b) = s.marks[s.idx];
                    if t > a && t < b + rise {
                        let x = ((t - a) / rise).min((b + rise - t) / rise).min(1.0);
                        let mut env = 0.5 - 0.5 * (PI * x).cos();
                        if s.qsb_db > 0.0 {
                            let db = -s.qsb_db * 0.5 * (1.0 + (2.0 * PI * s.qsb_f * t).sin());
                            env *= 10f64.powf(db / 20.0);
                        }
                        re += s.amp * env * s.phase.cos();
                        im += s.amp * env * s.phase.sin();
                    }
                }
            }
            match format {
                SampleFormat::S8 => {
                    bytes.push((re * 128.0).round().clamp(-127.0, 127.0) as i8 as u8);
                    bytes.push((im * 128.0).round().clamp(-127.0, 127.0) as i8 as u8);
                }
                SampleFormat::U8 => {
                    bytes.push((re * 127.5 + 127.5).round().clamp(0.0, 255.0) as u8);
                    bytes.push((im * 127.5 + 127.5).round().clamp(0.0, 255.0) as u8);
                }
                SampleFormat::Cs16 => {
                    bytes.extend_from_slice(&((re * 32767.0).clamp(-32767.0, 32767.0) as i16).to_le_bytes());
                    bytes.extend_from_slice(&((im * 32767.0).clamp(-32767.0, 32767.0) as i16).to_le_bytes());
                }
                SampleFormat::Cf32 => {
                    bytes.extend_from_slice(&(re as f32).to_le_bytes());
                    bytes.extend_from_slice(&(im as f32).to_le_bytes());
                }
                // Real audio: the real part (tones above the centre appear as USB audio).
                SampleFormat::S16mono => {
                    bytes.extend_from_slice(&((re * 32767.0).clamp(-32767.0, 32767.0) as i16).to_le_bytes());
                }
            }
        }
        for s in sts.iter_mut() {
            s.phase %= 2.0 * PI;
        }
        if out.write_all(&bytes).is_err() {
            return Ok(()); // reader went away
        }
        i = end;
    }
    out.flush()?;
    Ok(())
}
