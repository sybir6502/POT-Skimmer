mod analyzer;
mod cluster;
mod cat;
mod i18n;
mod decoder;
mod dsp;
mod engine;
mod siggen;
mod gui;
mod morse;
mod source;
mod spots;

use anyhow::Result;
use clap::{Args, Parser, Subcommand, ValueEnum};
use clap::{CommandFactory, FromArgMatches};
use engine::{Engine, EngineConfig, Shared};
use i18n::{t, tf, Lang, M};
use std::ffi::OsString;
use source::{SampleFormat, SourceKind};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Parser)]
#[command(
    name = "skimmer",
    version,
    about = "Multi-channel CW decoder (skimmer) for SDR receivers",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
    #[command(flatten)]
    run: RunArgs,
    /// Interface language: en, pl, it, de, es, uk, hr
    #[arg(long, global = true, value_enum, ignore_case = true)]
    #[allow(dead_code)] // consumed in prepare_args, kept here for --help
    lang: Option<Lang>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Graphical window with waterfall and list of decoded stations (default)
    Gui(RunArgs),
    /// Decode in the terminal: prints spots, channel texts at the end
    Decode(RunArgs),
    /// Generate a test IQ signal with several CW stations
    Gen(GenArgs),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SourceArg {
    Hackrf,
    Rsp1,
    Rtlsdr,
    Audio,
    File,
    Stdin,
}

#[derive(Args, Clone, Debug)]
pub struct RunArgs {
    /// IQ sample source
    #[arg(long, value_enum, default_value_t = SourceArg::Hackrf)]
    pub source: SourceArg,
    /// IQ file (for --source file)
    #[arg(long)]
    pub file: Option<PathBuf>,
    /// Sample format of file/stdin
    #[arg(long, value_enum, default_value_t = SampleFormat::S8)]
    pub format: SampleFormat,
    /// Input sample rate [Hz]
    #[arg(long, default_value_t = 2_000_000.0)]
    pub rate: f64,
    /// Centre of the decoded band [kHz]
    #[arg(long, default_value_t = 7020.0)]
    pub freq: f64,
    /// Width of the decoded band [kHz]
    #[arg(long, default_value_t = 50.0)]
    pub span: f64,
    /// Centre frequency of the file/stdin recording [kHz] (default = --freq)
    #[arg(long)]
    pub input_center: Option<f64>,
    /// HackRF: LNA gain (0-40, step 8)
    #[arg(long, default_value_t = 24)]
    pub lna: u32,
    /// HackRF: VGA gain (0-62, step 2)
    #[arg(long, default_value_t = 30)]
    pub vga: u32,
    /// HackRF: enable RF preamplifier (+14 dB)
    #[arg(long)]
    pub amp: bool,
    /// RSP1: gain in dB (1-102)
    #[arg(long, default_value_t = 60.0)]
    pub rsp_gain: f32,
    /// RTL-SDR: gain in dB (0 = automatic)
    #[arg(long, default_value_t = 40.0)]
    pub rtl_gain: f32,
    /// RTL-SDR: direct sampling for HF (0 = off, 1 = I input, 2 = Q input, e.g. RTL-SDR Blog V3)
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=2))]
    pub rtl_direct: u8,
    /// RTL-SDR: upconverter frequency [kHz], e.g. 125000 for Ham It Up (0 = none)
    #[arg(long, default_value_t = 0.0)]
    pub upconverter: f64,
    /// Audio: capture device (ALSA name, e.g. plughw:CARD=Device,DEV=0; auto = first USB sound card)
    #[arg(long, default_value = "auto")]
    pub audio_device: String,
    /// Audio: transceiver mode when CAT is not used
    #[arg(long, value_enum, default_value_t = cat::Sideband::Usb)]
    pub audio_mode: cat::Sideband,
    /// Audio: CW pitch [Hz] when CAT is not used
    #[arg(long, default_value_t = 600.0)]
    pub cw_pitch: f64,
    /// Audio: CAT serial port for the dial frequency and mode (auto, none or e.g. /dev/ttyUSB0)
    #[arg(long, default_value = "auto")]
    pub cat: String,
    /// Audio: CAT baud rate tried first (others are tried automatically)
    #[arg(long, default_value_t = 38400)]
    pub cat_baud: u32,
    /// Audio: CAT protocol (auto, yaesu, icom, or an Icom CI-V address in hex, e.g. 94 for the IC-7300)
    #[arg(long, default_value = "auto")]
    pub cat_protocol: String,
    /// HackRF: tuning offset from band centre [kHz] (avoids the DC spike)
    #[arg(long, default_value_t = 250.0)]
    pub lo_offset: f64,
    /// File: play back in real time
    #[arg(long)]
    pub realtime: bool,
    /// File: play back in a loop
    #[arg(long = "loop")]
    pub looping: bool,
    /// Telnet server (DX cluster) port for spots, 0 = disabled
    #[arg(long, default_value_t = 7300)]
    pub telnet_port: u16,
    /// Callsign used as the "spotter" in the telnet server
    #[arg(long, default_value = "SKIMMER")]
    pub mycall: String,
    /// Operator name shown in the telnet greeting (default: the callsign)
    #[arg(long, default_value = "")]
    pub op_name: String,
    /// Station location (QTH) shown in the telnet greeting
    #[arg(long, default_value = "")]
    pub qth: String,
    /// 6-character Maidenhead locator shown in the telnet greeting (needed by the RBN Aggregator)
    #[arg(long, default_value = "")]
    pub grid: String,
}

impl RunArgs {
    pub fn station(&self) -> cluster::Station {
        cluster::Station {
            call: self.mycall.clone(),
            name: self.op_name.clone(),
            qth: self.qth.clone(),
            grid: self.grid.clone(),
        }
    }
}

impl Default for RunArgs {
    fn default() -> Self {
        Cli::parse_from(["skimmer"]).run
    }
}

impl RunArgs {
    pub fn engine_config(&self) -> Result<EngineConfig> {
        let source = match self.source {
            SourceArg::Hackrf => SourceKind::Hackrf { lna: self.lna, vga: self.vga, amp: self.amp },
            SourceArg::Rsp1 => SourceKind::Rsp1 { gain: self.rsp_gain },
            SourceArg::Rtlsdr => SourceKind::RtlSdr {
                gain: self.rtl_gain,
                direct: self.rtl_direct,
                upconverter_hz: self.upconverter * 1e3,
            },
            SourceArg::Audio => SourceKind::Audio {
                device: self.audio_device.clone(),
                cat: Some(self.cat.clone()),
                baud: self.cat_baud,
                cat_protocol: self.cat_protocol.clone(),
                manual: cat::RigState {
                    dial_hz: self.freq * 1e3,
                    mode: self.audio_mode,
                    pitch_hz: self.cw_pitch,
                },
            },
            SourceArg::File => SourceKind::File {
                path: self
                    .file
                    .clone()
                    .ok_or_else(|| anyhow::anyhow!(t(M::ErrFileNeedsPath)))?,
                realtime: self.realtime,
                looping: self.looping,
            },
            SourceArg::Stdin => SourceKind::Stdin,
        };
        Ok(EngineConfig {
            source,
            format: match self.source {
                SourceArg::Hackrf => SampleFormat::S8,
                SourceArg::Rsp1 => SampleFormat::Cs16,
                SourceArg::Rtlsdr => SampleFormat::U8,
                SourceArg::Audio => SampleFormat::S16mono,
                _ => self.format,
            },
            rate: self.rate,
            band_center_hz: self.freq * 1e3,
            span_hz: self.span * 1e3,
            input_center_hz: self.input_center.unwrap_or(self.freq) * 1e3,
            lo_offset_hz: self.lo_offset * 1e3,
        })
    }
}

#[derive(Args)]
struct GenArgs {
    /// Output file ("-" = stdout)
    #[arg(short, long, default_value = "-")]
    out: String,
    /// Input sample rate [Hz]
    #[arg(long, default_value_t = 2_000_000.0)]
    rate: f64,
    /// Centre frequency of the recording [kHz]
    #[arg(long, default_value_t = 7200.0)]
    center: f64,
    /// Length [s]
    #[arg(long, default_value_t = 60.0)]
    seconds: f64,
    /// Noise RMS level (full scale = 1)
    #[arg(long, default_value_t = 0.08)]
    noise: f64,
    /// SNR offset applied to all stations [dB]
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    snr_offset: f64,
    /// Sample format
    #[arg(long, value_enum, default_value_t = SampleFormat::S8)]
    format: SampleFormat,
    /// Random seed
    #[arg(long, default_value_t = 12345)]
    seed: u64,
}

/// Pick the language before clap runs (so `--help` is translated) and remove
/// the language option from the arguments, so it may appear anywhere:
/// `--lang pl`, `--lang=pl` or `lang=PL`. `SKIMMER_LANG` is the fallback.
fn prepare_args() -> Vec<OsString> {
    let mut lang = std::env::var("SKIMMER_LANG").ok().and_then(|v| Lang::parse(&v));
    let mut out = Vec::new();
    let mut it = std::env::args_os();
    if let Some(prog) = it.next() {
        out.push(prog);
    }
    let mut value: Option<String> = None;
    while let Some(arg) = it.next() {
        let lower = arg.to_string_lossy().to_lowercase();
        if lower == "--lang" {
            value = Some(it.next().map(|v| v.to_string_lossy().to_string()).unwrap_or_default());
        } else if let Some(v) = lower.strip_prefix("--lang=").or_else(|| lower.strip_prefix("lang=")) {
            value = Some(v.to_string());
        } else {
            out.push(arg);
        }
    }
    if let Some(v) = value {
        match Lang::parse(&v) {
            Some(l) => lang = Some(l),
            None => {
                eprintln!("{} ('{v}')", t(M::ArgLang));
                std::process::exit(2);
            }
        }
    }
    if let Some(l) = lang {
        i18n::set(l);
    }
    out
}

fn localize_run_args(cmd: clap::Command) -> clap::Command {
    cmd.mut_args(|a| {
        let m = match a.get_id().as_str() {
            "source" => M::ArgSource,
            "file" => M::ArgFile,
            "format" => M::ArgFormat,
            "rate" => M::ArgRate,
            "freq" => M::ArgFreq,
            "span" => M::ArgSpan,
            "input_center" => M::ArgInputCenter,
            "lna" => M::ArgLna,
            "vga" => M::ArgVga,
            "amp" => M::ArgAmp,
            "lo_offset" => M::ArgLoOffset,
            "rsp_gain" => M::ArgRspGain,
            "rtl_gain" => M::ArgRtlGain,
            "rtl_direct" => M::ArgRtlDirect,
            "upconverter" => M::ArgUpconverter,
            "audio_device" => M::ArgAudioDevice,
            "audio_mode" => M::ArgAudioMode,
            "cw_pitch" => M::ArgCwPitch,
            "cat" => M::ArgCat,
            "cat_baud" => M::ArgCatBaud,
            "cat_protocol" => M::ArgCatProtocol,
            "realtime" => M::ArgRealtime,
            "looping" => M::ArgLoop,
            "telnet_port" => M::ArgTelnetPort,
            "mycall" => M::ArgMycall,
            "op_name" => M::ArgOpName,
            "qth" => M::ArgQth,
            "grid" => M::ArgGrid,
            "lang" => M::ArgLang,
            _ => return a,
        };
        a.help(t(m))
    })
}

fn localized_command() -> clap::Command {
    let cmd = localize_run_args(Cli::command().about(t(M::About)));
    cmd.mut_subcommand("gui", |s| localize_run_args(s.about(t(M::CmdGui))))
        .mut_subcommand("decode", |s| localize_run_args(s.about(t(M::CmdDecode))))
        .mut_subcommand("gen", |s| {
            s.about(t(M::CmdGen)).mut_args(|a| {
                let m = match a.get_id().as_str() {
                    "out" => M::GenOut,
                    "rate" => M::ArgRate,
                    "center" => M::GenCenter,
                    "seconds" => M::GenSeconds,
                    "noise" => M::GenNoise,
                    "snr_offset" => M::GenSnrOffset,
                    "format" => M::ArgFormat,
                    "seed" => M::GenSeed,
                    "lang" => M::ArgLang,
                    _ => return a,
                };
                a.help(t(m))
            })
        })
}

fn main() {
    let args = prepare_args();
    let matches = localized_command().get_matches_from(args);
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    if let Err(e) = run(cli) {
        eprintln!("{e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        Some(Cmd::Gen(g)) => {
            let mut stations = siggen::default_stations();
            for s in stations.iter_mut() {
                s.snr_db += g.snr_offset;
            }
            let mut out: Box<dyn std::io::Write> = if g.out == "-" {
                Box::new(std::io::BufWriter::new(std::io::stdout().lock()))
            } else {
                Box::new(std::io::BufWriter::new(std::fs::File::create(&g.out)?))
            };
            siggen::generate(&mut out, &stations, g.rate, g.center * 1e3, g.seconds, g.noise, g.format, g.seed)
        }
        Some(Cmd::Decode(r)) => decode(r),
        Some(Cmd::Gui(r)) => gui::run(r),
        None => gui::run(cli.run),
    }
}

fn decode(r: RunArgs) -> Result<()> {
    let cfg = r.engine_config()?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    let (stx, srx) = crossbeam_channel::unbounded::<spots::Spot>();
    let cluster = if r.telnet_port != 0 {
        match cluster::Cluster::start(r.telnet_port, &r.station()) {
            Ok(c) => {
                eprintln!("{}", tf(M::TelnetListening, &[&r.telnet_port, &c.node_call()]));
                Some(c)
            }
            Err(e) => {
                eprintln!("{}", tf(M::TelnetOpenErr, &[&r.telnet_port, &e]));
                None
            }
        }
    } else {
        None
    };
    let mycall = format!("{}-#", r.mycall.to_uppercase());
    let cluster_seg = cluster.clone();
    let set_segment = |sh: &Shared| {
        if let Some(c) = &cluster_seg {
            c.set_segment(sh.freq_range.0, sh.freq_range.1);
        }
    };
    let printer = std::thread::spawn(move || {
        for s in srx {
            println!("{}", s.cluster_line(&mycall));
            if let Some(c) = &cluster {
                c.add_skimmer_spot(&s);
            }
        }
    });
    let engine = Engine::start(cfg, shared.clone(), Some(stx))?;
    set_segment(&shared.lock().unwrap());
    eprintln!("{}", shared.lock().unwrap().status);
    let live = matches!(r.source, SourceArg::Hackrf | SourceArg::Rsp1 | SourceArg::Rtlsdr | SourceArg::Audio);
    if live {
        // Live: print a channel summary every 10 s until Ctrl-C.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            let sh = shared.lock().unwrap();
            set_segment(&sh);
            let load = format!("{:.0}", sh.dsp_load * 100.0);
            eprintln!("{}", tf(M::LiveSummary, &[&sh.channels.len(), &load]));
            if !sh.rig.is_empty() {
                eprintln!("TRX: {}", sh.rig);
            }
            for c in &sh.channels {
                let t: String = c.text.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect();
                eprintln!("{:9.2} {:3.0}wpm {:3.0}dB  {}", c.freq_hz / 1e3, c.wpm, c.snr_db, t);
            }
        }
    }
    engine.wait();
    let _ = printer.join();
    let sh = shared.lock().unwrap();
    println!("\n{}", tf(M::ChannelsHeader, &[&sh.channels.len()]));
    for c in &sh.channels {
        let t: String = c.text.chars().rev().take(90).collect::<Vec<_>>().into_iter().rev().collect();
        println!("{:9.2} kHz {:3.0} WPM {:3.0} dB | {}", c.freq_hz / 1e3, c.wpm, c.snr_db, t.trim());
    }
    Ok(())
}
