//! Decoder test set: random stations with realistic impairments, run through
//! the same analyzer and decoder as live reception, scored against the text
//! that was really sent.

use crate::analyzer::{Analyzer, ChannelView};
use crate::engine::AUDIO_NOISE_HALF_WIN;
use crate::i18n::{t, tf, M};
use crate::siggen::{Rng, Station, Synth};
use crate::spots::{as_callsign, Spot};
use anyhow::Result;
use num_complex::Complex32;
use std::collections::HashSet;
use std::fmt::Write as _;

const PREFIXES: &[&str] = &[
    "SP", "SQ", "SO", "SN", "DL", "DJ", "DK", "DM", "G", "M", "F", "I", "IZ", "IK", "IS0", "IT9", "EA",
    "EA8", "OK", "OL", "OM", "HA", "YO", "LZ", "UA", "RA", "R", "UR", "UT", "UX", "YL", "LY", "ES",
    "OH", "SM", "SA", "LA", "OZ", "PA", "PD", "ON", "HB9", "OE", "S5", "9A", "E7", "YU", "Z3", "SV",
    "TA", "4X", "JA", "JH", "W", "K", "N", "AA", "KB", "VE", "VA", "VK", "ZL", "PY", "LU", "ZS", "CT",
    "CT3", "EI", "GM", "GW", "EW", "ER", "4L", "UN", "KP4", "VU", "BY", "BV", "HL", "DU", "YB", "9K",
    "A6", "5B", "TF", "OY", "OX", "KH6", "CE", "CX", "HK", "XE",
];

const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// A random, plausible amateur callsign.
pub fn random_call(rng: &mut Rng) -> String {
    loop {
        let p = PREFIXES[rng.below(PREFIXES.len())];
        let mut c = p.to_string();
        if !p.ends_with(|ch: char| ch.is_ascii_digit()) {
            c.push((b'0' + rng.below(10) as u8) as char);
        }
        let n = [1, 2, 2, 3, 3, 3][rng.below(6)];
        for _ in 0..n {
            c.push(LETTERS[rng.below(26)] as char);
        }
        if rng.chance(0.03) {
            c.push_str("/P");
        }
        if as_callsign(&c).is_some() {
            return c;
        }
    }
}

/// A typical transmission of station `c`.
pub fn random_text(rng: &mut Rng, c: &str) -> String {
    let o = random_call(rng);
    let nr = 1 + rng.below(999);
    match rng.below(9) {
        0 => format!("CQ CQ DE {c} {c} K"),
        1 => format!("CQ CQ CQ DE {c} {c} {c} K"),
        2 => format!("CQ TEST {c} {c}"),
        3 => format!("CQ {c} {c} TEST"),
        4 => format!("TU {c} TEST"),
        5 => format!("{o} 5NN {nr:03} TU {c}"),
        6 => format!("CQ DX DE {c} {c} K"),
        7 => format!("{o} DE {c} UR RST 599 599 BK"),
        _ => format!("CQ CQ DE {c} {c} PSE K"),
    }
}

/// Impairments drawn for one station.
pub struct Impair {
    pub wpm: f64,
    pub jitter: f64,
    pub qsb_db: f64,
    pub char_gap: f64,
}

pub fn random_impair(rng: &mut Rng, wpm: (f64, f64)) -> Impair {
    Impair {
        wpm: rng.range(wpm.0, wpm.1),
        jitter: if rng.chance(0.4) { rng.range(0.03, 0.15) } else { 0.0 },
        qsb_db: if rng.chance(0.3) { rng.range(3.0, 12.0) } else { 0.0 },
        char_gap: if rng.chance(0.25) { rng.range(1.2, 1.8) } else { 1.0 },
    }
}

#[derive(Clone)]
pub struct BenchCfg {
    pub runs: u64,
    pub seconds: f64,
    pub stations: usize,
    pub snr: (f64, f64),
    pub wpm: (f64, f64),
    pub seed: u64,
    pub audio: bool,
    pub threads: usize,
    pub neural: Option<std::sync::Arc<crate::neural::Model>>,
}

struct Rec {
    run: u64,
    freq_hz: f64,
    call: String,
    snr_db: f64,
    imp: Impair,
    spotted: bool,
    sent: String,
    decoded: String,
    errors: usize,
}

struct RunOut {
    recs: Vec<Rec>,
    spots: usize,
    busted: Vec<String>,
}

fn run_one(cfg: &BenchCfg, run: u64) -> RunOut {
    let mut rng = Rng::new(cfg.seed.wrapping_mul(1_000_003).wrapping_add(run));
    let (rate, half, spacing) = if cfg.audio { (3000.0, 1250.0, 150.0) } else { (50_000.0, 19_000.0, 150.0) };
    let n = if cfg.audio { cfg.stations.min(6) } else { cfg.stations };
    let mut freqs: Vec<f64> = Vec::new();
    while freqs.len() < n {
        let f = rng.range(-half, half);
        if freqs.iter().all(|g| (g - f).abs() >= spacing) {
            freqs.push(f);
        }
    }
    let mut stations = Vec::new();
    let mut calls = Vec::new();
    let mut imps = Vec::new();
    for &f in &freqs {
        let call = random_call(&mut rng);
        let imp = random_impair(&mut rng, cfg.wpm);
        let snr = rng.range(cfg.snr.0, cfg.snr.1);
        stations.push(Station {
            jitter: imp.jitter,
            qsb_db: imp.qsb_db,
            char_gap: imp.char_gap,
            ..Station::new(f, imp.wpm, snr, &random_text(&mut rng, &call))
        });
        calls.push(call);
        imps.push(imp);
    }
    let mut synth = Synth::new(&stations, rate, 0.0, cfg.seconds, 0.1, rng.0);
    let mut an = Analyzer::new(rate, 0.0);
    if let Some(m) = &cfg.neural {
        an.set_neural(m.clone());
    }
    if cfg.audio {
        an.set_noise_half_win(AUDIO_NOISE_HALF_WIN);
    }
    an.keep_retired = true;
    let total = (cfg.seconds * rate) as usize;
    let mut buf = Vec::with_capacity(8192);
    let mut spots: Vec<Spot> = Vec::new();
    let mut done = 0;
    while done < total {
        buf.clear();
        let m = (total - done).min(8192);
        for _ in 0..m {
            let (re, im) = synth.next();
            buf.push(Complex32::new(re as f32, im as f32));
        }
        an.process(&buf);
        spots.append(&mut an.spots_out);
        done += m;
    }
    an.finish();
    spots.append(&mut an.spots_out);
    let mut chans: Vec<ChannelView> = an.views();
    chans.append(&mut an.retired);
    chans.sort_by_key(|c| c.id);

    // Every callsign that was really on the air in this run.
    let on_air: HashSet<String> = stations
        .iter()
        .flat_map(|s| s.text.split_whitespace().filter_map(as_callsign).collect::<Vec<_>>())
        .collect();
    let mut busted: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for s in &spots {
        if !on_air.contains(&s.call) && seen.insert((s.call.clone(), (s.freq_hz / 100.0).round() as i64)) {
            busted.push(s.call.clone());
        }
    }
    let recs = stations
        .iter()
        .enumerate()
        .map(|(i, st)| {
            let decoded = chans
                .iter()
                .filter(|c| (c.freq_hz - st.freq_hz).abs() <= 30.0)
                .map(|c| c.text.trim())
                .collect::<Vec<_>>()
                .join(" ");
            let decoded = normalize(&decoded);
            let sent = normalize(&synth.sent()[i]);
            let errors = edit_distance(&sent, &decoded);
            Rec {
                run,
                freq_hz: st.freq_hz,
                call: calls[i].clone(),
                snr_db: st.snr_db,
                imp: Impair { ..imps[i] },
                spotted: spots.iter().any(|s| s.call == calls[i] && (s.freq_hz - st.freq_hz).abs() < 100.0),
                sent,
                decoded,
                errors,
            }
        })
        .collect();
    RunOut { recs, spots: spots.len(), busted }
}

fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Levenshtein distance over characters.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let sub = prev[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            cur[j] = sub.min(prev[j] + 1).min(cur[j - 1] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[derive(Default)]
struct Acc {
    n: usize,
    spotted: usize,
    errors: usize,
    chars: usize,
}

impl Acc {
    fn add(&mut self, r: &Rec) {
        self.n += 1;
        self.spotted += usize::from(r.spotted);
        self.errors += r.errors;
        self.chars += r.sent.chars().count();
    }
    fn row(&self, label: &str) -> String {
        if self.n == 0 {
            return format!("{label:<14} {:>8}\n", 0);
        }
        format!(
            "{label:<14} {:>8} {:>8.1}% {:>8.1}%\n",
            self.n,
            100.0 * self.spotted as f64 / self.n as f64,
            100.0 * self.errors as f64 / self.chars.max(1) as f64
        )
    }
}

pub fn run(cfg: &BenchCfg, json: Option<&str>) -> Result<String> {
    let threads = cfg.threads.max(1);
    let mut outs: Vec<(u64, RunOut)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads as u64)
            .map(|t| {
                sc.spawn(move || {
                    (0..cfg.runs)
                        .filter(|r| r % threads as u64 == t)
                        .map(|r| (r, run_one(cfg, r)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    outs.sort_by_key(|o| o.0);
    let recs: Vec<&Rec> = outs.iter().flat_map(|o| o.1.recs.iter()).collect();
    let spots: usize = outs.iter().map(|o| o.1.spots).sum();
    let busted: Vec<&String> = outs.iter().flat_map(|o| o.1.busted.iter()).collect();

    let mut rep = String::new();
    let _ = writeln!(
        rep,
        "{}",
        tf(
            M::BenchHeader,
            &[
                &cfg.runs,
                &recs.len(),
                &cfg.seconds,
                &format!("{}…{}", cfg.snr.0, cfg.snr.1),
                &cfg.seed,
                &if cfg.audio { "audio" } else { "IQ" },
            ]
        )
    );
    let head = format!("{:<14} {:>8} {:>9} {:>9}\n", t(M::BenchColSnr), t(M::BenchColStations), t(M::BenchColSpotted), "CER");
    rep.push('\n');
    rep.push_str(&head);
    let edges = [-100.0, 0.0, 5.0, 10.0, 15.0, 20.0, 1000.0];
    for w in edges.windows(2) {
        let mut a = Acc::default();
        recs.iter().filter(|r| r.snr_db >= w[0] && r.snr_db < w[1]).for_each(|r| a.add(r));
        let label = match (w[0] < -50.0, w[1] > 500.0) {
            (true, _) => format!("< {}", w[1]),
            (_, true) => format!(">= {}", w[0]),
            _ => format!("{}…{}", w[0], w[1]),
        };
        rep.push_str(&a.row(&label));
    }
    let mut all = Acc::default();
    recs.iter().for_each(|r| all.add(r));
    rep.push_str(&all.row(t(M::BenchAll)));

    rep.push('\n');
    rep.push_str(&format!("{:<14} {:>8} {:>9} {:>9}\n", t(M::BenchColCond), t(M::BenchColStations), t(M::BenchColSpotted), "CER"));
    type Cond = (M, fn(&Impair) -> bool);
    let conds: [Cond; 4] = [
        (M::CondClean, |i| i.jitter == 0.0 && i.qsb_db == 0.0 && i.char_gap == 1.0),
        (M::CondHand, |i| i.jitter > 0.0),
        (M::CondQsb, |i| i.qsb_db > 0.0),
        (M::CondGaps, |i| i.char_gap > 1.0),
    ];
    for (m, f) in conds {
        let mut a = Acc::default();
        recs.iter().filter(|r| f(&r.imp)).for_each(|r| a.add(r));
        rep.push_str(&a.row(t(m)));
    }
    rep.push('\n');
    let shown: Vec<&str> = busted.iter().take(20).map(|s| s.as_str()).collect();
    let _ = writeln!(
        rep,
        "{}",
        tf(
            M::BenchBusted,
            &[
                &spots,
                &busted.len(),
                &format!("{:.1}", 100.0 * busted.len() as f64 / recs.len().max(1) as f64),
                &shown.join(" "),
            ]
        )
    );

    if let Some(path) = json {
        let mut j = String::from("{\n  \"stations\": [\n");
        for (k, r) in recs.iter().enumerate() {
            let _ = writeln!(
                j,
                "    {{\"run\": {}, \"freq_hz\": {:.1}, \"call\": {}, \"snr_db\": {:.2}, \"wpm\": {:.1}, \"jitter\": {:.3}, \"qsb_db\": {:.1}, \"char_gap\": {:.2}, \"spotted\": {}, \"errors\": {}, \"sent\": {}, \"decoded\": {}}}{}",
                r.run,
                r.freq_hz,
                jstr(&r.call),
                r.snr_db,
                r.imp.wpm,
                r.imp.jitter,
                r.imp.qsb_db,
                r.imp.char_gap,
                r.spotted,
                r.errors,
                jstr(&r.sent),
                jstr(&r.decoded),
                if k + 1 < recs.len() { "," } else { "" }
            );
        }
        let b: Vec<String> = busted.iter().map(|s| jstr(s)).collect();
        let _ = write!(j, "  ],\n  \"spots\": {},\n  \"busted\": [{}]\n}}\n", spots, b.join(", "));
        std::fs::write(path, j)?;
    }
    Ok(rep)
}

pub fn jstr(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance() {
        assert_eq!(edit_distance("CQ DE SP5ABC", "CQ DE SP5ABC"), 0);
        assert_eq!(edit_distance("CQ DE SP5ABC", "CQ DE SP5AB"), 1);
        assert_eq!(edit_distance("IZ2FME", "IZ2F ME"), 1);
        assert_eq!(edit_distance("", "ABC"), 3);
    }

    #[test]
    fn calls_are_valid() {
        let mut rng = Rng::new(7);
        for _ in 0..500 {
            assert!(as_callsign(&random_call(&mut rng)).is_some());
        }
    }
}
