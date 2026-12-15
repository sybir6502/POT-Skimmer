//! Basic DSP building blocks: FIR design, NCO, decimating downconverter.

use num_complex::Complex32;
use std::f64::consts::PI;

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
    for k in 1..50 {
        term *= (half / k as f64) * (half / k as f64);
        sum += term;
        if term < sum * 1e-12 {
            break;
        }
    }
    sum
}

/// Design a linear-phase low-pass FIR with a Kaiser window.
/// `pass` and `stop` are edge frequencies in Hz, `fs` the sample rate.
pub fn kaiser_lowpass(fs: f64, pass: f64, stop: f64, atten_db: f64) -> Vec<f32> {
    let dw = 2.0 * PI * (stop - pass) / fs;
    let mut n = ((atten_db - 7.95) / (2.285 * dw)).ceil() as usize + 1;
    if n.is_multiple_of(2) {
        n += 1;
    }
    n = n.max(5);
    let beta = if atten_db > 50.0 {
        0.1102 * (atten_db - 8.7)
    } else if atten_db >= 21.0 {
        0.5842 * (atten_db - 21.0).powf(0.4) + 0.07886 * (atten_db - 21.0)
    } else {
        0.0
    };
    let fc = (pass + stop) / 2.0 / fs; // cycles per sample
    let m = (n - 1) as f64 / 2.0;
    let i0b = bessel_i0(beta);
    let mut h: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 - m;
            let sinc = if t == 0.0 {
                2.0 * fc
            } else {
                (2.0 * PI * fc * t).sin() / (PI * t)
            };
            let r = t / m;
            let w = bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0b;
            sinc * w
        })
        .collect();
    let sum: f64 = h.iter().sum();
    for v in h.iter_mut() {
        *v /= sum;
    }
    h.into_iter().map(|v| v as f32).collect()
}

/// Polyphase-free decimating FIR (computes only the kept outputs).
pub struct Decimator {
    taps: Vec<f32>,
    factor: usize,
    buf: Vec<Complex32>,
    pos: usize,
    phase: usize,
}

impl Decimator {
    pub fn new(taps: Vec<f32>, factor: usize) -> Self {
        let n = taps.len();
        Self {
            taps,
            factor,
            buf: vec![Complex32::new(0.0, 0.0); 2 * n],
            pos: 0,
            phase: 0,
        }
    }

    pub fn process(&mut self, input: &[Complex32], out: &mut Vec<Complex32>) {
        let n = self.taps.len();
        for &x in input {
            self.buf[self.pos] = x;
            self.buf[self.pos + n] = x;
            self.pos += 1;
            if self.pos == n {
                self.pos = 0;
            }
            self.phase += 1;
            if self.phase == self.factor {
                self.phase = 0;
                let win = &self.buf[self.pos..self.pos + n];
                let mut re = 0.0f32;
                let mut im = 0.0f32;
                for (t, s) in self.taps.iter().zip(win) {
                    re += t * s.re;
                    im += t * s.im;
                }
                out.push(Complex32::new(re, im));
            }
        }
    }
}

/// Numerically controlled oscillator (complex mixer).
pub struct Nco {
    rot: num_complex::Complex64,
    phasor: num_complex::Complex64,
    count: usize,
}

impl Nco {
    pub fn new(freq_hz: f64, fs: f64) -> Self {
        let w = 2.0 * PI * freq_hz / fs;
        Self {
            rot: num_complex::Complex64::new(w.cos(), w.sin()),
            phasor: num_complex::Complex64::new(1.0, 0.0),
            count: 0,
        }
    }

    /// Multiply samples in place by the oscillator.
    pub fn mix(&mut self, data: &mut [Complex32]) {
        if self.rot.im == 0.0 && self.rot.re == 1.0 {
            return;
        }
        for s in data.iter_mut() {
            let p = Complex32::new(self.phasor.re as f32, self.phasor.im as f32);
            *s *= p;
            self.phasor *= self.rot;
            self.count += 1;
            if self.count == 4096 {
                self.count = 0;
                let n = self.phasor.norm();
                self.phasor /= n;
            }
        }
    }
}

/// Frequency shift followed by a chain of decimators.
pub struct Ddc {
    nco: Nco,
    stages: Vec<Decimator>,
    work: Vec<Complex32>,
    tmp: Vec<Complex32>,
    pub out_rate: f64,
}

fn factorize(mut d: usize) -> Vec<usize> {
    let mut out = Vec::new();
    while d > 1 {
        let f = (2..=16.min(d)).rev().find(|f| d.is_multiple_of(*f)).unwrap_or(d);
        let f = if (2..=16).contains(&f) || f == d { f } else { d };
        out.push(f);
        d /= f;
    }
    out
}

impl Ddc {
    /// `shift_hz`: frequency (relative to input baseband) that should end up at 0 Hz.
    pub fn new(in_rate: f64, shift_hz: f64, decim: usize) -> Self {
        let out_rate = in_rate / decim as f64;
        let pass = 0.42 * out_rate;
        let mut rate = in_rate;
        let mut stages = Vec::new();
        for f in factorize(decim) {
            let o = rate / f as f64;
            let stop = o - pass;
            let taps = kaiser_lowpass(rate, pass, stop, 70.0);
            stages.push(Decimator::new(taps, f));
            rate = o;
        }
        Self {
            nco: Nco::new(-shift_hz, in_rate),
            stages,
            work: Vec::new(),
            tmp: Vec::new(),
            out_rate,
        }
    }

    pub fn process(&mut self, input: &[Complex32], out: &mut Vec<Complex32>) {
        self.work.clear();
        self.work.extend_from_slice(input);
        self.nco.mix(&mut self.work);
        for st in self.stages.iter_mut() {
            self.tmp.clear();
            st.process(&self.work, &mut self.tmp);
            std::mem::swap(&mut self.work, &mut self.tmp);
        }
        out.extend_from_slice(&self.work);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factorization() {
        assert_eq!(factorize(40), vec![10, 4]);
        assert_eq!(factorize(10), vec![10]);
        assert_eq!(factorize(17), vec![17]);
    }

    #[test]
    fn ddc_shifts_tone() {
        let fs = 2_000_000.0;
        let f = 312_500.0 + 1000.0;
        let input: Vec<Complex32> = (0..200_000)
            .map(|i| {
                let ph = 2.0 * PI * f * i as f64 / fs;
                Complex32::new(ph.cos() as f32, ph.sin() as f32)
            })
            .collect();
        let mut ddc = Ddc::new(fs, 312_500.0, 40);
        let mut out = Vec::new();
        ddc.process(&input, &mut out);
        assert_eq!(out.len(), 5000);
        // Tone should now be at +1 kHz with unit amplitude.
        let tail = &out[1000..];
        let amp: f32 = tail.iter().map(|c| c.norm()).sum::<f32>() / tail.len() as f32;
        assert!((amp - 1.0).abs() < 0.01, "amp {amp}");
        let ph: f32 = tail.windows(2).map(|w| (w[1] * w[0].conj()).arg()).sum::<f32>()
            / (tail.len() - 1) as f32;
        let freq = ph as f64 * ddc.out_rate / (2.0 * PI);
        assert!((freq - 1000.0).abs() < 1.0, "freq {freq}");
    }
}
