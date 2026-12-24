//! Folder names as IMAP writes them: modified UTF-7 (RFC 3501, 5.1.3), where everything that is
//! not ASCII stands as base64 between `&` and `-`.

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+,";

pub fn encoded(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut run: Vec<u16> = Vec::new();
    for c in name.chars() {
        if matches!(c, ' '..='~') {
            push_run(&mut out, &mut run);
            out.push(c);
            if c == '&' {
                out.push('-');
            }
        } else {
            run.extend_from_slice(c.encode_utf16(&mut [0; 2]));
        }
    }
    push_run(&mut out, &mut run);
    out
}

fn push_run(out: &mut String, run: &mut Vec<u16>) {
    if run.is_empty() {
        return;
    }
    out.push('&');
    let bytes: Vec<u8> = run.drain(..).flat_map(u16::to_be_bytes).collect();
    for chunk in bytes.chunks(3) {
        let mut group = [0; 4];
        group[1..=chunk.len()].copy_from_slice(chunk);
        let group = u32::from_be_bytes(group);
        for digit in 0..=chunk.len() {
            let value = (group >> (18 - 6 * digit)) & 63;
            out.push(char::from(DIGITS[value as usize]));
        }
    }
    out.push('-');
}

/// The name in plain text, or as it stands when it is not valid modified UTF-7.
pub fn decoded(name: &str) -> String {
    try_decoded(name).unwrap_or_else(|| name.to_string())
}

fn try_decoded(name: &str) -> Option<String> {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some((plain, after)) = rest.split_once('&') {
        out.push_str(plain);
        let (run, remaining) = after.split_once('-')?;
        if run.is_empty() {
            out.push('&');
        } else {
            out.push_str(&decoded_run(run)?);
        }
        rest = remaining;
    }
    out.push_str(rest);
    Some(out)
}

fn decoded_run(run: &str) -> Option<String> {
    let (mut units, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for byte in run.bytes() {
        let value = DIGITS.iter().position(|digit| *digit == byte)?;
        bits = (bits << 6) | value as u32;
        count += 6;
        if count >= 16 {
            count -= 16;
            units.push((bits >> count) as u16);
            bits &= (1 << count) - 1;
        }
    }
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_survive_both_ways() {
        for (plain, wire) in [
            ("INBOX", "INBOX"),
            ("Tom & Jerry", "Tom &- Jerry"),
            ("Entwürfe", "Entw&APw-rfe"),
            ("台北", "&U,BTFw-"),
            ("Hóa đơn/2026", "H&APM-a &AREBoQ-n/2026"),
            ("📎", "&2D3czg-"),
        ] {
            assert_eq!(encoded(plain), wire);
            assert_eq!(decoded(wire), plain);
        }
    }

    #[test]
    fn a_name_in_another_form_is_kept() {
        for name in ["a&b", "&!!-", "&2D0-"] {
            assert_eq!(decoded(name), name);
        }
    }
}
