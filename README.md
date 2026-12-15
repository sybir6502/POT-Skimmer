# skimmer — multi-channel CW decoder for SDR (Linux)

[Polski](README.pl.md)

Decodes every telegraphy (CW) signal in a chosen slice of a band
(25–200 kHz) at the same time. It shows a waterfall with callsigns and a list
of channels with the received text. Detected stations are published as spots,
also over telnet in DX-cluster format.

> **Supported hardware:** at the moment only the **HackRF One** is supported.
> Support for more SDR devices is in progress. Until then, other receivers that
> can stream IQ samples to stdout may work through `--source stdin` (see
> [Other sources](#other-sources)), but they have not been tested.

## Requirements

* Rust (cargo)
* for HackRF: `sudo apt install hackrf` (the `hackrf_transfer` program and udev rules)

## Building

```sh
cargo build --release
```

## Running

GUI with a HackRF on 40 m (default 7020 kHz ±25 kHz):

```sh
target/release/skimmer
target/release/skimmer --freq 14030 --span 100 --lna 24 --vga 30
```

The HackRF is tuned 250 kHz above the band centre (`--lo-offset`), so its DC
spike falls outside the decoded range. HF reception needs an antenna connected
directly to the HackRF (it covers from 1 MHz). A band-pass filter or a
preamplifier helps. LNA/VGA gains are set with the sliders in the window.

Terminal mode (no window): spots on stdout, telnet server on port 7300:

```sh
target/release/skimmer decode --freq 7020 --mycall SP5XYZ
```

Logging programs (N1MM, Log4OM, CQRLOG…) can connect to `localhost:7300`
as they would to a DX cluster.

### Other sources

```sh
# IQ file (s8/u8/cs16/cf32), e.g. recorded with hackrf_transfer -r file.iq
skimmer --source file --file file.iq --input-center 7200 --freq 7020 --realtime --loop

# any program writing IQ to stdout, e.g. rtl_sdr (u8) — untested
rtl_sdr -f 7200000 -s 2048000 - | skimmer decode --source stdin --format u8 \
        --rate 2048000 --input-center 7200 --freq 7020
```

### Test signal

The built-in generator creates a recording with eight CW stations at various
speeds (16–40 WPM) and SNRs (8–25 dB), including hand keying and fading (QSB):

```sh
skimmer gen --seconds 60 -o test.iq
skimmer --source file --file test.iq --input-center 7200 --freq 7020 --realtime --loop
```

## Language

Messages, the GUI and `--help` are in English by default. Choose another
language anywhere on the command line (case-insensitive):

```sh
skimmer lang=PL
skimmer --lang de decode
SKIMMER_LANG=it skimmer --help
```

Available: `en`, `pl` (Polish), `it` (Italian), `de` (German), `es` (Spanish),
`uk` (Ukrainian, also `ua`), `hr` (Croatian). In the GUI the language can also
be switched from the list in the top-right corner.

## How it works

1. **DDC** — frequency shift (NCO) and multi-stage decimation with FIR
   filters (Kaiser window, 70 dB) from 2 MS/s down to the span.
2. **Spectrum analysis** — FFT with a Hann window, ~48 Hz bins and a hop of
   1/8 of the window (~2.6 ms). Noise is estimated as the 30th percentile of
   the average power within ±2 kHz.
3. **Detection** — a channel is created when a bin often exceeds the noise by
   8 dB, is a local maximum and is not a sidelobe of a stronger signal. It is
   dropped after 30 s of silence.
4. **Decoder (one per channel)**
   * coherent matched filter: complex bin output, residual frequency offset
     removed, averaged over ½ dot (bandwidth narrows for slower stations);
   * signal level as the 80th percentile of the envelope over 2.5 s plus a
     fast peak follower; threshold halfway (in dB) between noise and signal,
     with hysteresis;
   * speed from 2-means clustering of element lengths, with correction of
     the threshold bias (difference between mean dot and mean gap);
   * interference rejection: short pulses, short gaps, carriers, isolated
     “E/I/T” between transmissions.
5. **Spots** — a call is reported after at least 2 occurrences in a CQ/DE/TEST
   context (or 3 without context). Variants differing by one character from a
   more frequent call are rejected. The same call is reported again after
   10 minutes.

## Diagnostics

* `SKIMMER_TRACE=7040.0 skimmer decode ...` — prints element timings for the
  channel at that frequency (kHz).
* `SKIMMER_SCREENSHOT=file.png:20 skimmer ...` — saves a screenshot of the
  window after 20 s and exits.

## License

MIT, see [LICENSE](LICENSE).
