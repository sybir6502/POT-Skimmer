//! Configuration file: `key = value` lines whose keys are the long
//! command-line options (`mycall = SP5XYZ`, `grid = KO02MF`, `source = audio`).
//! Values from the file are inserted before the command-line arguments, so
//! anything given on the command line wins.

use std::path::PathBuf;

/// `$SKIMMER_CONFIG`, else `$XDG_CONFIG_HOME/pot-skimmer/pot-skimmer.conf`,
/// else `~/.config/pot-skimmer/pot-skimmer.conf`; the file of the program's
/// earlier name (`skimmer/skimmer.conf`) is used while the new one is missing.
pub fn default_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SKIMMER_CONFIG") {
        return Some(PathBuf::from(p));
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let new = base.join("pot-skimmer").join("pot-skimmer.conf");
    let old = base.join("skimmer").join("skimmer.conf");
    Some(if !new.exists() && old.exists() { old } else { new })
}

/// Parse the file into (key, value) pairs. Keys use dashes (`op-name`);
/// underscores are accepted. Errors carry the line number.
pub fn parse(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("line {}: expected `key = value`: {line}", n + 1));
        };
        let key = k.trim().to_lowercase().replace('_', "-");
        let mut val = v.trim();
        // A comment after the value: "grid = KO02MF  # Warsaw".
        if let Some(i) = val.find(" #") {
            val = val[..i].trim_end();
        }
        let val = val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(val);
        if key.is_empty() {
            return Err(format!("line {}: empty key", n + 1));
        }
        out.push((key, val.to_string()));
    }
    Ok(out)
}

/// Turn pairs into command-line arguments. `flags` are the options that take
/// no value: `true`/`yes`/`1`/`on` adds the flag, anything else omits it.
pub fn to_args(pairs: &[(String, String)], flags: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in pairs {
        if flags.contains(k) {
            if matches!(v.to_lowercase().as_str(), "true" | "yes" | "1" | "on") {
                out.push(format!("--{k}"));
            }
        } else {
            out.push(format!("--{k}"));
            out.push(v.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_converts() {
        let text = "# station\nmycall = SQ5TK\nop_name = \"Jan Kowalski\"\ngrid = KO02MF  # Warsaw\n\namp = true\nrealtime = no\n";
        let p = parse(text).unwrap();
        assert_eq!(p[1], ("op-name".to_string(), "Jan Kowalski".to_string()));
        assert_eq!(p[2].1, "KO02MF");
        let flags = vec!["amp".to_string(), "realtime".to_string()];
        assert_eq!(
            to_args(&p, &flags),
            ["--mycall", "SQ5TK", "--op-name", "Jan Kowalski", "--grid", "KO02MF", "--amp"]
        );
        assert!(parse("just text").is_err());
    }
}
