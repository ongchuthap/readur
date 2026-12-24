//! What a VietQR payment code says: pairs of a two-digit tag and a two-digit length before each
//! value, with a checksum at the end.

const NAPAS: &str = "A000000727";
const TO_ACCOUNT: &str = "QRIBFTTA";

/// A bank account to pay into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    /// The bank's six digits.
    pub bin: String,
    pub account: String,
    pub amount: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Transfer(Transfer),
    /// It pays a shop or a card and holds no account number.
    NoAccount,
    /// The checksum or the structure is wrong.
    Broken,
}

/// Reads the text inside a payment code; `None` when `text` is something else.
pub fn parse(text: &str) -> Option<Payload> {
    let text = text.trim();
    if !text.starts_with("000201") || text.chars().any(char::is_control) {
        return None;
    }
    Some(read(text).unwrap_or(Payload::Broken))
}

fn read(text: &str) -> Option<Payload> {
    // The checksum covers its own tag and length.
    let (body, sum) = text.split_at_checked(text.len().checked_sub(4)?)?;
    if !body.ends_with("6304") || u16::from_str_radix(sum, 16).ok()? != checksum(body.as_bytes()) {
        return None;
    }
    let fields = fields(text)?;
    let napas = fields
        .iter()
        .filter(|(tag, _)| (26..=51).contains(tag))
        .filter_map(|(_, value)| self::fields(value))
        .find(|inner| of(inner, 0) == Some(NAPAS));
    let Some(napas) = napas.filter(|n| of(n, 2).is_none_or(|service| service == TO_ACCOUNT)) else {
        return Some(Payload::NoAccount);
    };
    let receiver = self::fields(of(&napas, 1)?)?;
    let more = of(&fields, 62).and_then(self::fields).unwrap_or_default();
    Some(Payload::Transfer(Transfer {
        bin: of(&receiver, 0)?.into(),
        account: of(&receiver, 1)?.into(),
        amount: of(&fields, 54).map(Into::into),
        message: of(&more, 8).map(Into::into),
    }))
}

/// The tagged values of `text`, or `None` when their lengths do not add up.
fn fields(text: &str) -> Option<Vec<(u8, &str)>> {
    let mut rest = text;
    let mut found = Vec::new();
    while !rest.is_empty() {
        let tag = rest.get(..2)?.parse().ok()?;
        let length: usize = rest.get(2..4)?.parse().ok()?;
        rest = &rest[4..];
        let end = match rest.char_indices().nth(length) {
            Some((end, _)) => end,
            None if rest.chars().count() == length => rest.len(),
            None => return None,
        };
        found.push((tag, &rest[..end]));
        rest = &rest[end..];
    }
    Some(found)
}

fn of<'t>(fields: &[(u8, &'t str)], tag: u8) -> Option<&'t str> {
    fields.iter().find(|(t, _)| *t == tag).map(|(_, v)| *v)
}

/// CRC-16/CCITT-FALSE.
fn checksum(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |sum, byte| {
        (0..8).fold(sum ^ (u16::from(*byte) << 8), |sum, _| {
            (sum << 1) ^ if sum & 0x8000 == 0 { 0 } else { 0x1021 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACB: &str = "00020101021238530010A0000007270123000697041601092576788590208QRIBFTTA5303704540410005802VN62150811Chuyen tien6304BBB8";
    const VIETCOMBANK: &str = "00020101021138570010A00000072701270006970436011300110000123450208QRIBFTTA53037045802VN6304E2C8";

    fn sealed(body: &str) -> String {
        let body = format!("{body}6304");
        format!("{body}{:04X}", checksum(body.as_bytes()))
    }

    #[test]
    fn a_code_gives_the_account_to_pay() {
        assert_eq!(
            parse(ACB),
            Some(Payload::Transfer(Transfer {
                bin: "970416".into(),
                account: "257678859".into(),
                amount: Some("1000".into()),
                message: Some("Chuyen tien".into()),
            }))
        );
        let Some(Payload::Transfer(open)) = parse(&format!(" {VIETCOMBANK}\n")) else {
            panic!("not read");
        };
        assert_eq!((&*open.bin, &*open.account), ("970436", "0011000012345"));
        assert_eq!((open.amount, open.message), (None, None));
    }

    #[test]
    fn a_misread_code_is_not_trusted() {
        assert_eq!(
            parse(&ACB.replace("257678859", "257678858")),
            Some(Payload::Broken)
        );
        assert_eq!(parse("000201"), Some(Payload::Broken));
        assert_eq!(parse("0002010102ế"), Some(Payload::Broken));
        assert_eq!(parse(&sealed("0002013899A")), Some(Payload::Broken));
        assert_eq!(parse("0011000012345"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn shops_and_cards_have_no_account() {
        for body in [
            // VNPAY names a shop.
            "00020101021126280010A0000007750110010531418853037045802VN",
            "00020101021138600010A00000072701300006970436011697043600000000180208QRIBFTTC53037045802VN",
        ] {
            assert_eq!(parse(&sealed(body)), Some(Payload::NoAccount), "{body}");
        }
    }
}
