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
    pub text: String,
    /// Relative timing jitter (hand keying), e.g. 0.1.
    pub jitter: f64,
    /// Slow fading depth in dB (0 = none).
    pub qsb_db: f64,
    /// Stretch of the gaps between characters (1 = standard; 2 splits words
    /// for a decoder that expects standard spacing).
    pub char_gap: f64,
    /// Send the text once, starting at `start_s`, instead of repeating it.
    pub once: bool,
    pub start_s: f64,
}

impl Station {
    pub fn new(freq_hz: f64, wpm: f64, snr_db: f64, text: &str) -> Self {
        Station {
            freq_hz,
            wpm,
            snr_db,
            text: text.to_string(),
            jitter: 0.0,
            qsb_db: 0.0,
            char_gap: 1.0,
            once: false,
            start_s: -1.0,
        }
    }
}

pub fn default_stations() -> Vec<Station> {
    let s = |freq_khz: f64, wpm, snr_db, text, jitter, qsb_db| Station {
        jitter,
        qsb_db,
        ..Station::new(freq_khz * 1000.0, wpm, snr_db, text)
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

pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        // splitmix64 so that neighbouring seeds give unrelated streams
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }
    pub fn next_f64(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next_f64()
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next_f64() * n as f64) as usize).min(n.saturating_sub(1))
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.next_f64() < p
    }
    fn gauss(&mut self) -> (f64, f64) {
        let u1 = self.next_f64().max(1e-300);
        let u2 = self.next_f64();
        let r = (-2.0 * u1.ln()).sqrt();
        (r * (2.0 * PI * u2).cos(), r * (2.0 * PI * u2).sin())
    }
}

/// Key-down intervals (seconds) for a station over `seconds`, and the text
/// whose last element was sent before the end.
fn keying(st: &Station, seconds: f64, rng: &mut Rng) -> (Vec<(f64, f64)>, String) {
    let dot = 1.2 / st.wpm;
    let dash_ratio = 3.0 + st.jitter * 4.0 * (rng.next_f64() - 0.5);
    let j = |d: f64, rng: &mut Rng| d * (1.0 + st.jitter * rng.gauss().0).max(0.3);
    let mut out = Vec::new();
    let mut sent = String::new();
    let mut t = if st.start_s >= 0.0 { st.start_s } else { rng.next_f64() * 2.0 };
    'outer: while t < seconds {
        for word in st.text.split_whitespace() {
            for (ci, ch) in word.chars().enumerate() {
                if ci > 0 {
                    t += j(3.0 * dot * st.char_gap, rng) - dot;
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
                if t > seconds {
                    break 'outer;
                }
                if ci == 0 && !sent.is_empty() {
                    sent.push(' ');
                }
                sent.push(ch);
            }
            t += j(7.0 * dot, rng) - dot;
        }
        if st.once {
            break;
        }
        t += 1.5 + rng.next_f64() * 2.0; // pause between transmissions
    }
    (out, sent)
}

struct St {
    amp: f64,
    w: f64,
    phase: f64,
    marks: Vec<(f64, f64)>,
    idx: usize,
    qsb_db: f64,
    qsb_f: f64,
    qsb_ph: f64,
}

/// Sample-by-sample complex baseband synthesizer.
pub struct Synth {
    rng: Rng,
    sigma: f64,
    rate: f64,
    sts: Vec<St>,
    sent: Vec<String>,
    k: u64,
}

const RISE: f64 = 0.004;

impl Synth {
    pub fn new(stations: &[Station], rate: f64, center_hz: f64, seconds: f64, noise_rms: f64, seed: u64) -> Self {
        let mut rng = Rng(seed | 1);
        let sigma = noise_rms / std::f64::consts::SQRT_2; // per component
        let n0 = 2.0 * sigma * sigma / rate;
        let mut sent = Vec::new();
        let sts = stations
            .iter()
            .map(|s| {
                let snr = 10f64.powf(s.snr_db / 10.0);
                let (marks, text) = keying(s, seconds, &mut rng);
                sent.push(text);
                St {
                    amp: (snr * n0 * 50.0).sqrt(),
                    w: 2.0 * PI * (s.freq_hz - center_hz) / rate,
                    phase: rng.next_f64() * 2.0 * PI,
                    marks,
                    idx: 0,
                    qsb_db: s.qsb_db,
                    qsb_f: 0.1 + 0.05 * rng.next_f64(),
                    qsb_ph: rng.next_f64() * 2.0 * PI,
                }
            })
            .collect();
        Synth { rng, sigma, rate, sts, sent, k: 0 }
    }

    /// Text each station sent completely.
    pub fn sent(&self) -> &[String] {
        &self.sent
    }

    /// End of the last key-down of station `i` (seconds).
    pub fn last_mark_end(&self, i: usize) -> f64 {
        self.sts[i].marks.last().map(|m| m.1).unwrap_or(0.0)
    }

    /// True if station `i` is keyed at time `t`.
    pub fn keyed(&self, i: usize, t: f64) -> bool {
        let m = &self.sts[i].marks;
        let p = m.partition_point(|x| x.1 < t);
        p < m.len() && m[p].0 <= t
    }

    pub fn next(&mut self) -> (f64, f64) {
        let t = self.k as f64 / self.rate;
        self.k += 1;
        let (mut re, mut im) = self.rng.gauss();
        re *= self.sigma;
        im *= self.sigma;
        for s in self.sts.iter_mut() {
            while s.idx < s.marks.len() && s.marks[s.idx].1 + RISE < t {
                s.idx += 1;
            }
            s.phase += s.w;
            if s.phase > PI {
                s.phase -= 2.0 * PI;
            } else if s.phase < -PI {
                s.phase += 2.0 * PI;
            }
            if s.idx < s.marks.len() {
                let (a, b) = s.marks[s.idx];
                if t > a && t < b + RISE {
                    let x = ((t - a) / RISE).min((b + RISE - t) / RISE).min(1.0);
                    let mut env = 0.5 - 0.5 * (PI * x).cos();
                    if s.qsb_db > 0.0 {
                        let db = -s.qsb_db * 0.5 * (1.0 + (2.0 * PI * s.qsb_f * t + s.qsb_ph).sin());
                        env *= 10f64.powf(db / 20.0);
                    }
                    re += s.amp * env * s.phase.cos();
                    im += s.amp * env * s.phase.sin();
                }
            }
        }
        (re, im)
    }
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
    let mut synth = Synth::new(stations, rate, center_hz, seconds, noise_rms, seed);
    let total = (seconds * rate) as usize;
    let chunk = 65536;
    let mut bytes: Vec<u8> = Vec::with_capacity(chunk * 8);
    let mut i = 0usize;
    while i < total {
        bytes.clear();
        let end = (i + chunk).min(total);
        for _ in i..end {
            let (re, im) = synth.next();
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
        if out.write_all(&bytes).is_err() {
            return Ok(()); // reader went away
        }
        i = end;
    }
    out.flush()?;
    Ok(())
}
