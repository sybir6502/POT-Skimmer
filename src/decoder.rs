//! Single-channel CW (Morse) decoder working on a per-frame power envelope.
//!
//! Input: one power sample (dB) per analysis frame plus a noise-floor reference.
//! The decoder tracks signal level, slices the envelope into marks/spaces,
//! estimates the keying speed adaptively and turns elements into text.

use crate::morse;
use num_complex::Complex32;
use std::collections::VecDeque;

pub struct CwDecoder {
    fr: f32, // frames per second
    ring: [Complex32; 64],
    ring_pos: usize,
    prev: Complex32,
    /// Accumulated frame-to-frame phase rotation (residual frequency offset).
    facc: Complex32,
    derot: Complex32,
    /// Noise power gain of an L-frame coherent average, index L.
    noise_gain: Vec<f32>,
    /// Mean raw length of dots and of element gaps: their difference is the
    /// slicing bias (threshold makes marks longer and spaces shorter).
    mark_dot: f32,
    space_elem: f32,
    /// Speed confirmed by clustering (dots and dashes clearly separated).
    locked: bool,
    lock_fail: u32,
    /// Recent smoothed envelope (dB) for percentile-based level estimation.
    hist: Vec<f32>,
    hist_pos: usize,
    pct_db: f32,
    peak_db: f32,
    snr_latched: f32,
    sel: Vec<f32>,
    sig_db: f32,
    noise_db: f32,
    on: bool,
    run: f32,                  // length of current state (frames)
    pending_mark: Option<f32>, // mark waiting for its trailing space to be long enough
    dot: f32,                  // estimated dot length (frames)
    marks: VecDeque<f32>,
    code: String,
    char_done: bool,
    word_done: bool,
    /// Decoded text (bounded).
    pub text: String,
    /// Text decoded since last `take_new`.
    new_text: String,
    pub last_mark_frame: u64,
    frame: u64,
    /// Print timing diagnostics to stderr.
    pub trace: bool,
    word_start: usize,
    /// When set, every raw mark and space (before glitch merging) is
    /// appended here for the Bayesian back end.
    pub segs: Option<Vec<crate::bayes::Seg>>,
    /// Sum over the current run of the envelope's distance from the
    /// threshold (dB).
    margin_acc: f32,
    /// Frames since the last raw transition.
    raw_run: f32,
    /// When set, every frame's envelope and levels are appended here for
    /// the frame-level Bayesian decoder.
    pub frames: Option<Vec<crate::bayes::Frame>>,
}

const MAX_TEXT: usize = 4000;

impl CwDecoder {
    /// `rho[d]`: correlation of the noise in one FFT bin between frames `d` apart.
    /// `offset_hz`: initial estimate of the signal offset from the bin centre.
    pub fn new(frame_rate: f32, rho: &[f32], offset_hz: f32) -> Self {
        let dot = 0.060 * frame_rate; // start at 20 WPM
        let noise_gain = (0..=64usize)
            .map(|l| {
                if l == 0 {
                    return 1.0;
                }
                let mut acc = l as f32;
                for d in 1..l {
                    acc += 2.0 * (l - d) as f32 * rho.get(d).copied().unwrap_or(0.0);
                }
                acc / (l * l) as f32
            })
            .collect();
        let w = 2.0 * std::f32::consts::PI * offset_hz / frame_rate;
        Self {
            fr: frame_rate,
            ring: [Complex32::new(0.0, 0.0); 64],
            ring_pos: 0,
            prev: Complex32::new(0.0, 0.0),
            facc: Complex32::from_polar(1e-12, w),
            derot: Complex32::new(1.0, 0.0),
            noise_gain,
            mark_dot: dot,
            space_elem: dot,
            locked: false,
            lock_fail: 0,
            hist: Vec::new(),
            hist_pos: 0,
            pct_db: -200.0,
            peak_db: -200.0,
            snr_latched: 0.0,
            sel: Vec::new(),
            sig_db: -200.0,
            noise_db: -200.0,
            on: false,
            run: 0.0,
            pending_mark: None,
            dot,
            marks: VecDeque::new(),
            code: String::new(),
            char_done: true,
            word_done: true,
            text: String::new(),
            new_text: String::new(),
            last_mark_frame: 0,
            frame: 0,
            trace: false,
            word_start: 0,
            segs: None,
            margin_acc: 0.0,
            raw_run: 0.0,
            frames: None,
        }
    }

    pub fn wpm(&self) -> f32 {
        1.2 * self.fr / self.dot
    }

    /// Current signal level above the noise (dB), as used by the slicer.
    pub fn level_db(&self) -> f32 {
        (self.sig_db - self.noise_db).max(0.0)
    }

    /// Signal-to-noise ratio at the time of the last decoded element.
    pub fn snr_db(&self) -> f32 {
        self.snr_latched
    }

    pub fn take_new(&mut self) -> String {
        std::mem::take(&mut self.new_text)
    }

    fn emit(&mut self, s: &str) {
        self.text.push_str(s);
        self.new_text.push_str(s);
        if self.text.len() > MAX_TEXT {
            let cut = self.text.len() - MAX_TEXT / 2;
            let cut = (cut..self.text.len())
                .find(|&i| self.text.is_char_boundary(i))
                .unwrap_or(cut);
            self.text.drain(..cut);
            self.word_start = self.word_start.saturating_sub(cut);
        }
    }

    fn min_dot(&self) -> f32 {
        0.020 * self.fr // 60 WPM
    }
    fn max_dot(&self) -> f32 {
        0.200 * self.fr // 6 WPM
    }

    /// Feed one frame. `z` is the phase-continuous complex output of the channel's
    /// FFT bin, `noise` the local noise power per bin (linear).
    pub fn process(&mut self, z: Complex32, noise: f32) {
        self.frame += 1;
        // Track the residual frequency offset from frame-to-frame phase steps
        // (power-weighted, so key-down frames dominate) and remove it.
        self.facc = self.facc * 0.997 + z * self.prev.conj();
        self.prev = z;
        let r = self.facc.norm();
        if r > 0.0 {
            self.derot *= (self.facc / r).conj();
        }
        if self.frame.is_multiple_of(1024) {
            self.derot /= self.derot.norm();
        }
        let y = z * self.derot;

        // Coherent moving average over ~half a dot: a matched filter whose
        // bandwidth narrows automatically for slower keying.
        self.ring[self.ring_pos] = y;
        let basis = if self.locked { self.dot } else { 0.030 * self.fr };
        let len = ((0.5 * basis).round() as usize).clamp(1, self.ring.len());
        let mut acc = Complex32::new(0.0, 0.0);
        for k in 0..len {
            acc += self.ring[(self.ring_pos + 64 - k) % 64];
        }
        self.ring_pos = (self.ring_pos + 1) % 64;
        let p = (acc / len as f32).norm_sqr();
        let x = 10.0 * (p + 1e-30).log10();

        let n = 10.0 * (noise * self.noise_gain[len] + 1e-30).log10();
        self.noise_db = n;

        // Signal level: upper percentile of the envelope over the last 2.5 s.
        // Independent of the slicer decisions, so errors cannot feed back.
        let cap = (2.5 * self.fr) as usize;
        if self.hist.len() < cap {
            self.hist.push(x);
        } else {
            self.hist[self.hist_pos] = x;
            self.hist_pos = (self.hist_pos + 1) % cap;
        }
        if self.frame % 8 == 1 || self.hist.len() < 64 {
            self.sel.clear();
            self.sel.extend_from_slice(&self.hist);
            let k = self.sel.len() * 8 / 10;
            let (_, v, _) = self
                .sel
                .select_nth_unstable_by(k, |a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            self.pct_db = *v;
        }
        // Fast peak follower catches the start of a transmission before the
        // percentile window has filled.
        self.peak_db = x.max(self.peak_db - 3.0 / self.fr);
        self.sig_db = self.pct_db.max(self.peak_db - 4.0);
        let s = self.sig_db.max(n);
        let range = s - n;
        if let Some(fr) = self.frames.as_mut() {
            fr.push(crate::bayes::Frame { x, n, s, len: len as f32 });
        }

        // Threshold midway (in dB) between noise and signal; the resulting
        // duration bias is measured and removed in the timing logic.
        let thr = (s - 6.0).max(n + range * 0.5);
        let h = (range * 0.2).clamp(0.5, 2.0);
        let squelch = range < 6.0;

        let new_on = if squelch {
            false
        } else if self.on {
            x > thr - h
        } else {
            x > thr + h
        };

        if new_on != self.on {
            if let Some(segs) = self.segs.as_mut() {
                // Lengths corrected for the slicing bias (marks come out
                // longer and spaces shorter by about twice the bias).
                let b = ((self.mark_dot - self.space_elem) / 2.0).clamp(-0.4 * self.dot, 0.6 * self.dot);
                let len = if self.on { self.raw_run - b } else { self.raw_run + b };
                segs.push(crate::bayes::Seg { on: self.on, len: len.max(0.5), margin: self.margin_acc / self.raw_run.max(1.0) });
            }
            self.margin_acc = 0.0;
            self.raw_run = 0.0;
            if self.on {
                // mark -> space: keep the mark pending until the gap proves real
                self.pending_mark = Some(self.run);
                self.last_mark_frame = self.frame;
                self.run = 0.0;
            } else {
                // space -> mark: a glitch gap re-joins the pending mark
                match self.pending_mark.take() {
                    Some(pm) if self.run < self.glitch_space() => self.run += pm,
                    _ => {
                        // real gap: learn element-gap length for bias estimation
                        if !self.char_done && self.run + self.bias() < 2.0 * self.dot {
                            self.space_elem += 0.1 * (self.run - self.space_elem);
                        }
                        self.run = 0.0;
                    }
                }
            }
            self.on = new_on;
        }
        self.run += 1.0;
        self.raw_run += 1.0;
        self.margin_acc += if squelch { -10.0 } else { (x - thr).clamp(-20.0, 20.0) };
        if !self.on {
            self.space_tick();
        } else if self.run > 8.0 * self.dot.max(self.min_dot()) && self.run > 0.5 * self.fr {
            // Long carrier: not keying. Drop partial character.
            self.code.clear();
            self.pending_mark = None;
        }
    }

    /// Length of the current space (bias-corrected), if the key is up.
    pub fn space_run(&self) -> Option<f32> {
        (!self.on).then(|| self.raw_run + self.bias())
    }

    fn glitch_space(&self) -> f32 {
        (0.4 * self.dot).max(2.0)
    }

    fn bias(&self) -> f32 {
        ((self.mark_dot - self.space_elem) / 2.0).clamp(-0.4 * self.dot, 0.6 * self.dot)
    }

    fn space_tick(&mut self) {
        let gap = self.run + self.bias();
        if gap >= self.glitch_space()
            && let Some(len) = self.pending_mark.take() {
                self.commit_mark(len);
            }
        if !self.code.is_empty() && !self.char_done && gap >= 2.0 * self.dot {
            let code = std::mem::take(&mut self.code);
            let s = morse::decode(&code).unwrap_or(if code.len() <= 7 { "*" } else { "" });
            self.emit(s);
            self.char_done = true;
            self.word_done = false;
        }
        if !self.word_done && self.char_done && gap >= 5.0 * self.dot {
            let word = &self.text[self.word_start.min(self.text.len())..];
            if is_noise_word(word) {
                // Isolated dits/dahs between transmissions are almost always noise.
                self.text.truncate(self.word_start.min(self.text.len()));
                self.new_text.push(' ');
            } else {
                self.emit(" ");
            }
            self.word_start = self.text.len();
            self.word_done = true;
        }
    }

    fn commit_mark(&mut self, raw: f32) {
        let len = raw - self.bias();
        if self.trace {
            eprintln!(
                "t={:.2}s mark raw={:.1} corr={:.1} dot={:.1} bias={:.1} locked={} S-N={:.1}",
                self.frame as f32 / self.fr, raw, len, self.dot, self.bias(), self.locked, self.sig_db - self.noise_db
            );
        }
        let min_mark = (0.4 * self.dot).max(0.010 * self.fr).max(3.0);
        if len < min_mark {
            return; // noise spike
        }
        if len > 5.0 * self.dot && (self.locked || len > 3.5 * self.max_dot()) {
            // far too long for a dash: merged elements or a carrier
            self.code.clear();
            return;
        }
        // Not locked yet: a long mark is most likely a dash of a slower
        // station than the current estimate (it starts at 20 WPM), so it is
        // kept and pulls the speed down instead of being thrown away.
        let is_dash = len > 2.0 * self.dot;
        self.code.push(if is_dash { '-' } else { '.' });
        if self.code.len() > 9 {
            self.code.clear();
        }
        self.char_done = false;
        self.snr_latched = self.sig_db - self.noise_db;

        // Speed tracking.
        if !is_dash {
            self.mark_dot += 0.1 * (raw - self.mark_dot);
        }
        let est = if is_dash { len / 3.0 } else { len };
        self.dot += 0.12 * (est - self.dot);
        self.marks.push_back(len);
        if self.marks.len() > 40 {
            self.marks.pop_front();
        }
        if self.marks.len() >= 5 {
            self.recluster();
        }
        self.dot = self.dot.clamp(self.min_dot(), self.max_dot());
    }

    /// 2-means clustering of recent mark lengths to re-anchor the dot estimate.
    fn recluster(&mut self) {
        let (mut lo, mut hi) = self
            .marks
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        if hi < lo * 1.8 {
            self.unlock_vote();
            return; // only one element type in history
        }
        for _ in 0..8 {
            let t = (lo + hi) / 2.0;
            let (mut sl, mut nl, mut sh, mut nh) = (0.0, 0, 0.0, 0);
            for &m in &self.marks {
                if m < t {
                    sl += m;
                    nl += 1;
                } else {
                    sh += m;
                    nh += 1;
                }
            }
            if nl == 0 || nh == 0 {
                self.unlock_vote();
                return;
            }
            lo = sl / nl as f32;
            hi = sh / nh as f32;
        }
        let ratio = hi / lo;
        if !(1.8..=5.0).contains(&ratio) {
            self.unlock_vote();
            return;
        }
        if (2.2..=4.2).contains(&ratio) {
            self.locked = true;
            self.lock_fail = 0;
        }
        // Dot length such that 2*dot is the midpoint between clusters.
        let target = (lo + hi) / 4.0;
        self.dot += 0.5 * (target - self.dot);
    }

    fn unlock_vote(&mut self) {
        self.lock_fail += 1;
        if self.lock_fail > 12 {
            self.locked = false;
        }
    }
}

/// Short words made only of the simplest characters are typical noise artefacts.
fn is_noise_word(w: &str) -> bool {
    !w.is_empty() && w.len() <= 3 && w.chars().all(|c| matches!(c, 'E' | 'I' | 'T' | '*'))
}
