//! Bayesian back end for the CW decoder: instead of deciding each mark and
//! space on its own, it keeps a beam of hypotheses about the whole sequence
//! and lets the most probable one win.
//!
//! Input: the raw marks and spaces of the classic decoder's slicer (lengths
//! corrected for the slicing bias, and how far the envelope was from the
//! threshold). Each hypothesis has its own dot length (speed), the Morse
//! elements of the character in progress and the text not yet committed.
//!
//! A mark can be a dot, a dash or noise; the space before it an element gap,
//! a character gap, a word gap or a fade inside one element. Every reading is
//! scored by
//! * the length: log-normal around 1, 3 or 7 dot lengths;
//! * how real the segment looks: a short blip barely above the threshold is
//!   likely noise, a gap barely below it likely a fade;
//! * how common the character is.
//!
//! Interpretation of a mark is delayed until the next space is understood
//! (a fade joins marks, a noise blip joins spaces). Text is committed when
//! nearly all of the probability agrees on it; the share that agrees is the
//! character's confidence.

use crate::morse;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// One raw mark (`on`) or space from the slicer.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub on: bool,
    /// Length in frames, corrected for the slicing bias.
    pub len: f32,
    /// Mean distance of the envelope from the threshold (dB): positive for
    /// marks, negative for spaces; near zero means doubtful.
    pub margin: f32,
}

#[derive(Clone)]
struct Hyp {
    /// Log probability, relative to the best hypothesis.
    score: f32,
    /// Dot length (frames).
    dot: f32,
    /// Elements of the character in progress.
    code: String,
    /// Mark not yet classified (waits for the following space).
    mark: Option<f32>,
    /// Space accumulated since that mark (noise blips included).
    space: f32,
    /// Text not yet committed.
    pending: String,
    /// This sender's character gap in dots (3 by the book; some stretch it).
    cgap: f32,
    /// The word in progress (committed or not).
    word: String,
}

impl Hyp {
    fn push_char(&mut self, c: char) {
        self.pending.push(c);
        self.word.push(c);
    }

    /// Ends the word: a callsign in the call database is likelier than
    /// one that only looks like a callsign (YO4NF against YO4N).
    fn end_word(&mut self) {
        let w = std::mem::take(&mut self.word);
        if crate::spots::as_callsign(&w).is_some() {
            self.score += match crate::spots::scp_known(&w) {
                Some(true) => par().scp_bonus,
                Some(false) => -par().scp_pen,
                None => 0.0,
            };
        }
        self.pending.push(' ');
    }
}

const BEAM: usize = 48;
/// Tunable parameters (SKIMMER_BAYES="sig_mark,sig_gap,margin0,margin_k,word_pen,fade_pen").
struct Par {
    sig_mark: f32,
    sig_gap: f32,
    margin0: f32,
    margin_k: f32,
    word_pen: f32,
    fade_pen: f32,
    scp_bonus: f32,
    scp_pen: f32,
}

fn par() -> &'static Par {
    static P: OnceLock<Par> = OnceLock::new();
    P.get_or_init(|| {
        let v: Vec<f32> = std::env::var("SKIMMER_BAYES")
            .ok()
            .map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect())
            .unwrap_or_default();
        let g = |i: usize, d: f32| v.get(i).copied().unwrap_or(d);
        Par { sig_mark: g(0, 0.38), sig_gap: g(1, 0.32), margin0: g(2, 0.5), margin_k: g(3, 1.5), word_pen: g(4, 0.5), fade_pen: g(5, 3.0), scp_bonus: g(6, 0.0), scp_pen: g(7, 0.0) }
    })
}
/// Share of probability that must agree before text is committed.
const COMMIT: f32 = 0.98;
/// Pending text longer than this is committed from the best hypothesis.
const MAX_PENDING: usize = 8;
/// Starting speeds (WPM).
const START_WPM: [f32; 9] = [8.0, 11.0, 14.0, 18.0, 22.0, 27.0, 32.0, 38.0, 45.0];

fn lognorm(x: f32, mean: f32, sigma: f32) -> f32 {
    let d = (x.max(0.1) / mean).ln() / sigma;
    -0.5 * d * d
}

/// log(1 / (1 + e^-x)), stable.
fn log_sigmoid(x: f32) -> f32 {
    if x > 0.0 { -(-x).exp().ln_1p() } else { x - x.exp().ln_1p() }
}

/// Log prior of each character (rough frequencies in amateur CW traffic:
/// English letters, many digits from calls, reports and serial numbers).
fn char_prior(c: char) -> f32 {
    static P: OnceLock<HashMap<char, f32>> = OnceLock::new();
    let p = P.get_or_init(|| {
        let w: &[(char, f32)] = &[
            ('E', 11.0), ('T', 9.0), ('A', 7.5), ('O', 6.5), ('I', 6.0), ('N', 6.5), ('S', 6.0),
            ('R', 6.0), ('H', 4.0), ('D', 4.0), ('L', 3.5), ('C', 3.5), ('U', 3.0), ('M', 2.5),
            ('W', 2.5), ('F', 2.0), ('G', 2.0), ('Y', 2.0), ('P', 2.0), ('B', 1.8), ('V', 1.2),
            ('K', 3.0), ('J', 0.6), ('X', 0.7), ('Q', 1.0), ('Z', 0.6), ('0', 1.5), ('1', 2.0),
            ('2', 2.0), ('3', 1.8), ('4', 1.5), ('5', 3.0), ('6', 1.3), ('7', 1.3), ('8', 1.2),
            ('9', 1.5), ('/', 0.4), ('?', 0.3), ('=', 0.1), ('.', 0.05), (',', 0.05),
        ];
        let sum: f32 = w.iter().map(|x| x.1).sum();
        w.iter().map(|&(c, v)| (c, (v / sum).ln())).collect()
    });
    p.get(&c).copied().unwrap_or(-9.0)
}

/// Codes that are a proper prefix of some character's code.
fn is_prefix(code: &str) -> bool {
    static P: OnceLock<HashSet<String>> = OnceLock::new();
    let set = P.get_or_init(|| {
        let mut s = HashSet::new();
        for c in (b'A'..=b'Z').chain(b'0'..=b'9').chain(*b"/?=.,") {
            if let Some(code) = morse::encode(c as char) {
                for k in 0..code.len() {
                    s.insert(code[..k].to_string());
                }
            }
        }
        s
    });
    set.contains(code)
}

/// The character for `code` and its log prior; unknown codes are possible
/// (a missed element) but unlikely.
fn char_of(code: &str) -> (char, f32) {
    match morse::decode(code).and_then(|s| s.chars().next()) {
        Some(c) => (c, char_prior(c)),
        None => ('*', -12.0),
    }
}

pub struct BayesDecoder {
    fr: f32,
    hyps: Vec<Hyp>,
    /// A long silence was already treated as the end of a word; the space
    /// still running is not counted again.
    flushed: bool,
    /// Committed text (bounded) and what was added since `take_new`.
    pub text: String,
    new_text: String,
    new_conf: Vec<f32>,
}

const MAX_TEXT: usize = 4000;

impl BayesDecoder {
    pub fn new(frame_rate: f32) -> Self {
        let mut d = BayesDecoder {
            fr: frame_rate,
            hyps: Vec::new(),
            flushed: true,
            text: String::new(),
            new_text: String::new(),
            new_conf: Vec::new(),
        };
        d.reset();
        d
    }

    fn reset(&mut self) {
        let keep: Vec<f32> = self.hyps.iter().take(3).map(|h| h.dot).collect();
        self.hyps = START_WPM
            .iter()
            .map(|w| 1.2 * self.fr / w)
            .chain(keep)
            .map(|dot| Hyp { score: 0.0, dot, code: String::new(), mark: None, space: 0.0, pending: String::new(), cgap: 3.0, word: String::new() })
            .collect();
    }

    pub fn take_new_conf(&mut self) -> (String, Vec<f32>) {
        (std::mem::take(&mut self.new_text), std::mem::take(&mut self.new_conf))
    }

    pub fn feed(&mut self, s: Seg) {
        if !s.on {
            if self.flushed {
                return; // already ended as a word gap
            }
            for h in &mut self.hyps {
                h.space += s.len;
            }
            return;
        }
        self.flushed = false;
        let mut next = Vec::with_capacity(self.hyps.len() * 8);
        for h in &self.hyps {
            expand_mark(h, s, &mut next);
        }
        self.prune(next);
        self.commit(false);
    }

    /// Called every frame with the length of the space in progress: a long
    /// silence ends the word without waiting for the next mark.
    pub fn tick(&mut self, space_run: Option<f32>) {
        let Some(run) = space_run else { return };
        if self.flushed || run < 7.0 * self.hyps[0].dot.max(0.02 * self.fr) {
            return;
        }
        let mut next = Vec::with_capacity(self.hyps.len());
        for h in &self.hyps {
            let mut h = h.clone();
            h.space += run;
            if let Some(m) = h.mark.take() {
                let Some(score) = classify_mark(&mut h, m) else { continue };
                h.score += score;
            }
            if !h.code.is_empty() {
                let (c, p) = char_of(&h.code);
                h.score += p;
                h.push_char(c);
                h.code.clear();
            }
            if !h.word.is_empty() {
                h.end_word();
            }
            h.space = 0.0;
            next.push(h);
        }
        if next.is_empty() {
            self.reset();
        } else {
            self.prune(next);
            self.commit(true);
        }
        self.flushed = true;
    }

    fn prune(&mut self, mut next: Vec<Hyp>) {
        next.sort_by(|a, b| b.score.total_cmp(&a.score));
        // Merge hypotheses that only differ slightly in speed.
        let mut seen = HashSet::new();
        next.retain(|h| {
            let key = (h.code.clone(), h.mark.map(|m| (m / h.dot * 4.0) as i32), (h.dot.ln() * 25.0) as i32, h.pending.clone());
            seen.insert(key)
        });
        next.truncate(BEAM);
        let best = next[0].score;
        for h in &mut next {
            h.score -= best;
        }
        self.hyps = next;
    }

    /// Commit text the beam agrees on; with `all`, everything of the best
    /// hypothesis.
    fn commit(&mut self, all: bool) {
        let w: Vec<f32> = self.hyps.iter().map(|h| h.score.exp()).collect();
        let total: f32 = w.iter().sum();
        let best = self.hyps[0].pending.clone();
        let mut n = 0;
        let mut conf = Vec::new();
        for (i, _) in best.char_indices() {
            let pre = &best[..=i];
            let agree: f32 = self.hyps.iter().zip(&w).filter(|(h, _)| h.pending.starts_with(pre)).map(|(_, w)| w).sum::<f32>() / total;
            if agree < COMMIT && !all && best.len() - i <= MAX_PENDING {
                break;
            }
            conf.push(agree);
            n = i + 1;
        }
        if n == 0 {
            return;
        }
        let out = best[..n].to_string();
        for h in &mut self.hyps {
            if h.pending.starts_with(&out) {
                h.pending.drain(..n);
            } else {
                h.score = f32::NEG_INFINITY; // disagrees with what was committed
            }
        }
        self.hyps.retain(|h| h.score.is_finite());
        for (c, p) in out.chars().zip(conf) {
            if c == ' ' && (self.text.is_empty() || self.text.ends_with(' ')) {
                continue;
            }
            self.text.push(c);
            self.new_text.push(c);
            self.new_conf.push(p);
        }
        if self.text.len() > MAX_TEXT {
            self.text.drain(..self.text.len() - MAX_TEXT / 2);
        }
    }
}

/// Score `m` as a dot or a dash of `h` (the better of the two) and append
/// it to `h.code`; None if the code cannot continue.
fn classify_mark(h: &mut Hyp, m: f32) -> Option<f32> {
    if h.code.len() >= 7 || !is_prefix(&h.code) {
        return None;
    }
    let sd = lognorm(m, h.dot, par().sig_mark);
    let sa = lognorm(m, 3.0 * h.dot, par().sig_mark);
    let (e, s, est) = if sd >= sa { ('.', sd, m) } else { ('-', sa, m / 3.0) };
    h.code.push(e);
    h.dot += 0.15 * (est - h.dot);
    Some(s)
}

/// All readings of hypothesis `h` followed by mark `s`.
fn expand_mark(h: &Hyp, s: Seg, out: &mut Vec<Hyp>) {
    // Prior that the mark is real, from how clearly it rose above the
    // threshold (a blip of 1 dB is often noise, 6 dB rarely).
    let p = par();
    let real = log_sigmoid((s.margin - p.margin0) * p.margin_k);
    let fake = log_sigmoid(-(s.margin - p.margin0) * p.margin_k) - 1.0;

    // Noise: the space simply continues.
    if h.mark.is_some() {
        let mut n = h.clone();
        n.space += s.len;
        n.score += fake;
        out.push(n);
    }

    let Some(prev) = h.mark else {
        // A blip in the silence between transmissions.
        let mut n = h.clone();
        n.score += fake;
        out.push(n);
        // Start of a word: nothing before this mark to classify.
        let mut n = h.clone();
        n.mark = Some(s.len);
        n.space = 0.0;
        n.score += real;
        out.push(n);
        return;
    };
    let gap = h.space;

    // Fade inside one element: the marks join.
    if gap < 0.6 * h.dot {
        let mut n = h.clone();
        n.mark = Some(prev + gap + s.len);
        n.space = 0.0;
        n.score += real - p.fade_pen + lognorm(gap, 0.15 * h.dot, 0.8);
        out.push(n);
    }

    // A real gap after a real element: classify the previous mark first.
    let mut base = h.clone();
    let Some(ms) = classify_mark(&mut base, prev) else { return };
    base.score += ms + real;
    base.mark = Some(s.len);
    base.space = 0.0;
    let dot = base.dot;

    // Element gap: the character continues.
    if base.code.len() < 7 && is_prefix(&base.code) {
        let mut n = base.clone();
        n.score += lognorm(gap, dot, par().sig_gap);
        n.dot += 0.05 * (gap - n.dot);
        out.push(n);
    }
    // Character gap and word gap: the character ends.
    let (c, cp) = char_of(&base.code);
    let mut n = base.clone();
    n.code.clear();
    n.push_char(c);
    n.score += cp;
    let mut w = n.clone();
    n.score += lognorm(gap, n.cgap * dot, par().sig_gap);
    n.cgap = (n.cgap + 0.15 * (gap / dot - n.cgap)).clamp(2.5, 5.0);
    out.push(n);
    w.end_word();
    let wgap = (7.0f32).max(1.8 * w.cgap) * dot;
    w.score += if gap >= wgap { 0.0 } else { lognorm(gap, wgap, par().sig_gap) } - p.word_pen;
    out.push(w);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feed perfect keying of `text` at `dot` frames per dot.
    fn key(d: &mut BayesDecoder, text: &str, dot: f32) {
        for word in text.split(' ') {
            for (ci, ch) in word.chars().enumerate() {
                if ci > 0 {
                    d.feed(Seg { on: false, len: 3.0 * dot, margin: -8.0 });
                }
                for (ei, e) in morse::encode(ch).unwrap().chars().enumerate() {
                    if ei > 0 {
                        d.feed(Seg { on: false, len: dot, margin: -8.0 });
                    }
                    d.feed(Seg { on: true, len: if e == '-' { 3.0 * dot } else { dot }, margin: 8.0 });
                }
            }
            d.feed(Seg { on: false, len: 7.0 * dot, margin: -8.0 });
        }
        d.tick(Some(20.0 * dot));
    }

    #[test]
    fn decodes_clean_keying() {
        for dot in [8.0, 15.0, 40.0] {
            let mut d = BayesDecoder::new(400.0);
            key(&mut d, "CQ TEST SP5ABC SP5ABC TEST", dot);
            assert_eq!(d.text.trim(), "CQ TEST SP5ABC SP5ABC TEST", "dot {dot}");
        }
    }

    #[test]
    fn ignores_noise_blip_and_fade() {
        let mut d = BayesDecoder::new(400.0);
        let dot = 15.0;
        key(&mut d, "TEST", dot);
        // "K" (-.-) with a noise blip in the first gap and a fade in the last dash
        let segs = [
            (true, 45.0, 8.0),
            (false, 6.0, -8.0),
            (true, 2.0, 0.5),
            (false, 7.0, -8.0),
            (true, 15.0, 8.0),
            (false, 15.0, -8.0),
            (true, 20.0, 8.0),
            (false, 3.0, -0.5),
            (true, 22.0, 8.0),
            (false, 120.0, -8.0),
        ];
        for (on, len, margin) in segs {
            d.feed(Seg { on, len, margin });
        }
        d.tick(Some(200.0));
        assert_eq!(d.text.trim(), "TEST K");
    }
}
