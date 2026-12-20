//! Morse code table.

const TABLE: &[(&str, &str)] = &[
    ("A", ".-"),
    ("B", "-..."),
    ("C", "-.-."),
    ("D", "-.."),
    ("E", "."),
    ("F", "..-."),
    ("G", "--."),
    ("H", "...."),
    ("I", ".."),
    ("J", ".---"),
    ("K", "-.-"),
    ("L", ".-.."),
    ("M", "--"),
    ("N", "-."),
    ("O", "---"),
    ("P", ".--."),
    ("Q", "--.-"),
    ("R", ".-."),
    ("S", "..."),
    ("T", "-"),
    ("U", "..-"),
    ("V", "...-"),
    ("W", ".--"),
    ("X", "-..-"),
    ("Y", "-.--"),
    ("Z", "--.."),
    ("0", "-----"),
    ("1", ".----"),
    ("2", "..---"),
    ("3", "...--"),
    ("4", "....-"),
    ("5", "....."),
    ("6", "-...."),
    ("7", "--..."),
    ("8", "---.."),
    ("9", "----."),
    (".", ".-.-.-"),
    (",", "--..--"),
    ("?", "..--.."),
    ("/", "-..-."),
    ("=", "-...-"),
    ("+", ".-.-."),
    ("-", "-....-"),
    ("(", "-.--."),
    (")", "-.--.-"),
    ("'", ".----."),
    (":", "---..."),
    ("\"", ".-..-."),
    ("@", ".--.-."),
    ("<SK>", "...-.-"),
    ("<SN>", "...-."),
    ("<BK>", "-...-.-"),
    ("<HH>", "........"),
];

/// Decode a dot/dash string (e.g. ".-") into text.
pub fn decode(code: &str) -> Option<&'static str> {
    TABLE.iter().find(|(_, c)| *c == code).map(|(t, _)| *t)
}

/// Encode a single character into a dot/dash string.
pub fn encode(ch: char) -> Option<&'static str> {
    let up = ch.to_ascii_uppercase();
    TABLE
        .iter()
        .find(|(t, _)| t.len() == 1 && t.starts_with(up))
        .map(|(_, c)| *c)
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip() {
        for ch in "ABCXYZ0123456789/?=".chars() {
            let code = super::encode(ch).unwrap();
            assert_eq!(super::decode(code).unwrap(), ch.to_string());
        }
    }
}
