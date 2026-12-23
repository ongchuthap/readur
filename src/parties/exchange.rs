//! Address books: vCard files from phones and mail programs, and CSV files from spreadsheets,
//! Google Contacts and Outlook.

use std::collections::{BTreeMap, BTreeSet};

use super::catalogue::{self, FieldShape, PartyKind};
use super::dates;
use crate::db::parties::StoredFact;
use crate::models::parties::{FactInput, PartyRef};

/// One entry of an address book.
#[derive(Debug)]
pub struct Entry {
    pub kind: PartyKind,
    pub name: String,
    pub facts: Vec<FactInput>,
}

/// Separates several values of one field in a CSV cell; Google Contacts uses " ::: ".
const SEPARATOR: &str = " ::: ";

fn fact(field: &str, value: &str) -> FactInput {
    FactInput {
        field: field.into(),
        value: Some(value.trim().into()),
        ..FactInput::default()
    }
}

/// The entries of a vCard file (versions 2.1 to 4.0). Entries without any name are left out.
pub fn read_vcards(text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut card: Vec<Property> = Vec::new();
    for line in unfold(text) {
        let Some(property) = Property::parse(&line) else {
            continue;
        };
        match (property.name.as_str(), property.raw.trim()) {
            ("BEGIN", _) => card.clear(),
            ("END", _) => entries.extend(entry(&card)),
            _ => card.push(property),
        }
    }
    entries
}

struct Property {
    name: String,
    /// Upper-cased parameters: "TYPE=WORK", "CELL".
    params: String,
    raw: String,
}

impl Property {
    fn parse(line: &str) -> Option<Self> {
        let mut quoted = false;
        let colon = line.char_indices().find_map(|(at, c)| {
            quoted ^= c == '"';
            (c == ':' && !quoted).then_some(at)
        })?;
        let (head, raw) = (&line[..colon], &line[colon + 1..]);
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        // Apple writes "item1.TEL".
        let name = name.rsplit('.').next().unwrap_or(name);
        let params = params.to_uppercase();
        let raw = if params.contains("QUOTED-PRINTABLE") {
            quoted_printable(raw)
        } else {
            raw.to_string()
        };
        Some(Self {
            name: name.to_uppercase(),
            params,
            raw,
        })
    }

    fn text(&self) -> String {
        unescape(&self.raw)
    }

    /// The parts of a structured value, separated by unescaped semicolons.
    fn parts(&self) -> Vec<String> {
        let mut parts = vec![String::new()];
        let mut escaped = false;
        for c in self.raw.chars() {
            if c == ';' && !escaped {
                parts.push(String::new());
                continue;
            }
            escaped = c == '\\' && !escaped;
            if let Some(last) = parts.last_mut() {
                last.push(c);
            }
        }
        parts.iter().map(|p| unescape(p)).collect()
    }
}

/// Joins continued lines: those starting with a space, and quoted-printable ones ending in "=".
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match lines.last_mut() {
            Some(last) if line.starts_with([' ', '\t']) => last.push_str(&line[1..]),
            Some(last)
                if last.ends_with('=') && last.to_uppercase().contains("QUOTED-PRINTABLE") =>
            {
                last.pop();
                last.push_str(line);
            }
            _ => lines.push(line.to_string()),
        }
    }
    lines
}

fn quoted_printable(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = value
            .get(at + 1..at + 3)
            .filter(|_| bytes[at] == b'=')
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            },
            _ => out.push(c),
        }
    }
    out.trim().to_string()
}

fn entry(card: &[Property]) -> Option<Entry> {
    let first = |name: &str| card.iter().find(|p| p.name == name);
    let text = |name: &str| first(name).map(Property::text).filter(|t| !t.is_empty());
    let structured = first("N").map(Property::parts).unwrap_or_default();
    let part = |i: usize| structured.get(i).filter(|p| !p.is_empty());
    // Family, middle, given: the order Vietnamese names are written in.
    let joined = [part(0), part(2), part(1)]
        .into_iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let organization = first("ORG")
        .and_then(|o| o.parts().into_iter().next())
        .filter(|o| !o.is_empty());
    let personal = text("FN").or(Some(joined).filter(|n| !n.is_empty()));
    let is_company = text("KIND").is_some_and(|k| k.eq_ignore_ascii_case("org"))
        || text("X-ABSHOWAS").is_some_and(|k| k.eq_ignore_ascii_case("company"))
        || personal.is_none();
    let (kind, name) = if is_company {
        (PartyKind::Organization, personal.or(organization)?)
    } else {
        (PartyKind::Person, personal?)
    };

    let person = kind == PartyKind::Person;
    let mut facts = Vec::new();
    for p in card {
        let is = |word: &str| p.params.contains(word);
        let value = p.text();
        let field = match p.name.as_str() {
            "TEL" if is("FAX") => "fax",
            "TEL" => "phone",
            "EMAIL" => "email",
            "URL" => "website",
            "NOTE" => "note",
            "NICKNAME" if person => "name.nickname",
            "BDAY" if person => "birth.date",
            "BDAY" => "founding.date",
            "DEATHDATE" if person => "death.date",
            "ANNIVERSARY" if person => "anniversary",
            "GENDER" if person => "gender",
            "TITLE" | "ROLE" if person => "employment.title",
            "ORG" if person => "employment.org",
            "IMPP" | "X-ZALO" | "X-SKYPE" if person => "messaging",
            "X-SOCIALPROFILE" => "social_profile",
            "ADR" if person && is("WORK") => "address.work",
            "ADR" if person => "address.current",
            "ADR" => "address.head_office",
            _ => continue,
        };
        let value = match p.name.as_str() {
            "ADR" => {
                let parts = p.parts();
                let written = parts.iter().filter(|p| !p.is_empty()).cloned();
                written.collect::<Vec<_>>().join(", ").replace('\n', ", ")
            }
            "ORG" => p.parts().into_iter().next().unwrap_or_default(),
            "BDAY" | "DEATHDATE" | "ANNIVERSARY" => vcard_date(&value),
            "TEL" => value.trim_start_matches("tel:").to_string(),
            "GENDER" => gender(&value).to_string(),
            _ => value,
        };
        if value.is_empty() {
            continue;
        }
        let mut read = fact(field, &value);
        if p.name == "TEL" && is("WORK") {
            read.note = Some("cơ quan".into());
        }
        facts.push(read);
    }
    Some(Entry { kind, name, facts })
}

/// "19480312", "1948-03-12T00:00:00Z" and "--0312" (no year) as they are written by hand.
fn vcard_date(value: &str) -> String {
    let day = value.split('T').next().unwrap_or(value);
    let digits: String = day.chars().filter(char::is_ascii_digit).collect();
    match (day.starts_with("--"), digits.len()) {
        (true, 4) => format!("{}/{}", &digits[2..], &digits[..2]),
        (false, 8) => format!("{}/{}/{}", &digits[6..], &digits[4..6], &digits[..4]),
        _ => day.to_string(),
    }
}

fn gender(value: &str) -> &str {
    match value.split(';').next().unwrap_or(value).trim() {
        "M" | "m" | "Male" | "male" => "Nam",
        "F" | "f" | "Female" | "female" => "Nữ",
        other => other,
    }
}

/// The entries of a CSV file with a header line. Columns are recognised by the names this
/// program writes, by field labels, and by those of Google Contacts and Outlook; the error names
/// what is missing.
pub fn read_csv(text: &str) -> Result<Vec<Entry>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let header = text.lines().next().unwrap_or_default();
    let count = |c: char| header.matches(c).count();
    let delimiter = [b',', b';', b'\t']
        .into_iter()
        .max_by_key(|d| count(char::from(*d)))
        .unwrap_or(b',');
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());
    let bad = |e: csv::Error| format!("The file is not valid CSV: {e}");
    let headers: Vec<String> = reader
        .headers()
        .map_err(bad)?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    let mut entries = Vec::new();
    for row in reader.records() {
        let row = row.map_err(bad)?;
        let cells: BTreeMap<&str, &str> = headers
            .iter()
            .map(String::as_str)
            .zip(row.iter().map(str::trim))
            .filter(|(_, cell)| !cell.is_empty())
            .collect();
        entries.extend(csv_entry(&headers, &cells));
    }
    if entries.is_empty() {
        return Err(
            "No column with a name was found (\"name\", \"Họ và tên\", \"First Name\")".into(),
        );
    }
    Ok(entries)
}

fn csv_entry(headers: &[String], cells: &BTreeMap<&str, &str>) -> Option<Entry> {
    let any = |names: &[&str]| names.iter().find_map(|n| cells.get(n).copied());
    let joined = [
        &["last name", "family name"][..],
        &["middle name", "additional name"],
        &["first name", "given name"],
    ]
    .into_iter()
    .filter_map(any)
    .collect::<Vec<_>>()
    .join(" ");
    let person = any(&[
        "name",
        "họ và tên",
        "họ tên",
        "tên",
        "full name",
        "display name",
        "file as",
    ])
    .map(str::to_string)
    .or(Some(joined).filter(|n| !n.is_empty()));
    let company = any(&["organization name", "company", "tên tổ chức", "tên công ty"]);
    let declared = any(&["kind", "loại"]).map(str::to_lowercase);
    let kind = match declared.as_deref() {
        Some("organization" | "tổ chức") => PartyKind::Organization,
        Some(_) => PartyKind::Person,
        None if person.is_none() || headers.iter().any(|h| h == "tên tổ chức") => {
            PartyKind::Organization
        }
        None => PartyKind::Person,
    };
    let name = person.or_else(|| company.map(str::to_string))?;
    let mut facts = Vec::new();
    for (header, cell) in cells {
        let Some(field) = column_field(kind, header) else {
            continue;
        };
        for value in cell.split(SEPARATOR.trim()) {
            let value = value.trim().replace('\n', ", ");
            if !value.is_empty() {
                facts.push(fact(&field, &value));
            }
        }
    }
    Some(Entry { kind, name, facts })
}

fn column_field(kind: PartyKind, header: &str) -> Option<String> {
    let known = catalogue::catalogue()
        .fields
        .iter()
        .filter(|f| f.kind == kind && f.shape != FieldShape::Document && f.key != catalogue::CUSTOM)
        .find(|f| {
            f.key == header || f.vi.to_lowercase() == header || f.en.to_lowercase() == header
        });
    if let Some(field) = known {
        return Some(field.key.clone());
    }
    let person = kind == PartyKind::Person;
    let field = match header {
        h if h.starts_with("phone ") && h.ends_with("value") => "phone",
        h if h.starts_with("e-mail ") && h.ends_with("value") => "email",
        h if h.starts_with("website ") && h.ends_with("value") => "website",
        h if h.starts_with("address ") && h.ends_with("formatted") => {
            return Some(
                if person {
                    "address.current"
                } else {
                    "address.head_office"
                }
                .into(),
            )
        }
        "mobile phone"
        | "home phone"
        | "business phone"
        | "primary phone"
        | "điện thoại"
        | "số điện thoại"
        | "sđt"
        | "di động" => "phone",
        "e-mail address" | "e-mail 2 address" | "e-mail 3 address" | "thư điện tử" => "email",
        "web page" => "website",
        "notes" => "note",
        "birthday" if person => "birth.date",
        "job title" | "organization title" | "chức vụ" if person => "employment.title",
        "organization name" | "company" | "nơi làm việc" | "đơn vị" if person => {
            "employment.org"
        }
        "department" | "organization department" if person => "employment.unit",
        "địa chỉ" if person => "address.current",
        "địa chỉ" => "address.head_office",
        "mã số thuế" => "id.tax",
        "cccd" | "căn cước" if person => "id.national",
        _ => return None,
    };
    Some(field.into())
}

/// A record and its accepted facts, for export.
pub struct Exported<'a> {
    pub party: PartyRef,
    pub facts: &'a [StoredFact],
}

/// What a fact says, in one line.
fn shown(f: &StoredFact) -> String {
    f.related_name
        .clone()
        .or_else(|| Some(f.value.clone()).filter(|v| !v.is_empty()))
        .or_else(|| f.start_text.clone())
        .or_else(|| f.number.clone())
        .or_else(|| f.note.clone())
        .unwrap_or_default()
}

/// vCard 4.0. Only what address books understand is written.
pub fn write_vcards(records: &[Exported]) -> String {
    let escape = |v: &str| {
        v.replace('\\', "\\\\")
            .replace('\n', "\\n")
            .replace(',', "\\,")
            .replace(';', "\\;")
    };
    let mut out = String::new();
    let mut line = |text: String| {
        out.push_str(&fold(&text));
        out.push_str("\r\n");
    };
    for Exported { party, facts } in records {
        line("BEGIN:VCARD".into());
        line("VERSION:4.0".into());
        if party.kind == PartyKind::Organization {
            line("KIND:org".into());
        }
        line(format!("FN:{}", escape(&party.name)));
        for f in facts.iter().filter(|f| f.end_text.is_none()) {
            let value = shown(f);
            let day = |f: &StoredFact| {
                let day = dates::span(f.start_text.as_deref()?).day()?;
                Some(day.format("%Y%m%d").to_string())
            };
            let property = match f.field.as_str() {
                "phone" => format!("TEL:{}", escape(&value)),
                "fax" => format!("TEL;TYPE=fax:{}", escape(&value)),
                "email" => format!("EMAIL:{}", escape(&value)),
                "website" => format!("URL:{value}"),
                "note" => format!("NOTE:{}", escape(&value)),
                "name.nickname" => format!("NICKNAME:{}", escape(&value)),
                "employment.title" => format!("TITLE:{}", escape(&value)),
                "employment.org" => format!("ORG:{}", escape(&value)),
                "address.current" | "address.permanent" | "address.head_office" => {
                    format!("ADR:;;{};;;;", escape(&value))
                }
                "address.work" => format!("ADR;TYPE=work:;;{};;;;", escape(&value)),
                "birth.date" => match day(f) {
                    Some(day) => format!("BDAY:{day}"),
                    None => format!("BDAY;VALUE=text:{}", escape(&value)),
                },
                "death.date" => match day(f) {
                    Some(day) => format!("DEATHDATE:{day}"),
                    None => format!("DEATHDATE;VALUE=text:{}", escape(&value)),
                },
                _ => continue,
            };
            line(property);
        }
        line(format!("UID:urn:uuid:{}", party.id));
        line("END:VCARD".into());
    }
    out
}

/// Lines longer than 75 bytes continue on the next one, after a space.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut width = 0;
    for c in line.chars() {
        if width + c.len_utf8() > 74 {
            out.push_str("\r\n ");
            width = 1;
        }
        width += c.len_utf8();
        out.push(c);
    }
    out
}

/// Every field in use as a column, headed by its key; [`read_csv`] reads it back.
pub fn write_csv(records: &[Exported]) -> Result<String, String> {
    let used: BTreeSet<&str> = records
        .iter()
        .flat_map(|r| r.facts.iter().map(|f| f.field.as_str()))
        .collect();
    let mut order: Vec<&str> = Vec::new();
    for field in &catalogue::catalogue().fields {
        let key = field.key.as_str();
        if used.contains(key) && !order.contains(&key) && field.shape != FieldShape::Document {
            order.push(key);
        }
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    let failed = |e: csv::Error| e.to_string();
    let header = ["kind", "name"].into_iter().chain(order.iter().copied());
    writer.write_record(header).map_err(failed)?;
    for Exported { party, facts } in records {
        let mut row = vec![party.kind.as_str().to_string(), party.name.clone()];
        row.extend(order.iter().map(|key| {
            let values = facts.iter().filter(|f| f.field == *key);
            let labelled = values.map(|f| match &f.label {
                Some(label) => format!("{label}: {}", shown(f)),
                None => shown(f),
            });
            safe_cell(labelled.collect::<Vec<_>>().join(SEPARATOR))
        }));
        writer.write_record(row).map_err(failed)?;
    }
    let bytes = writer.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// Spreadsheets run a cell starting with one of these as a formula. Phone numbers keep their "+".
fn safe_cell(cell: String) -> String {
    let formula = cell.starts_with(['=', '@'])
        || (cell.starts_with(['+', '-']) && cell.chars().any(char::is_alphabetic));
    if formula {
        format!("'{cell}")
    } else {
        cell
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(entry: &Entry) -> Vec<(&str, &str)> {
        let pairs = entry.facts.iter();
        pairs
            .map(|f| (f.field.as_str(), f.value.as_deref().unwrap()))
            .collect()
    }

    #[test]
    fn a_vcard_from_a_phone_is_read() {
        let read = read_vcards(
            "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Nguyễn;An;Văn;;\r\nFN:Nguyễn Văn An\r\n\
             item1.TEL;type=CELL:+84 912 345 678\r\nTEL;TYPE=WORK,FAX:024 1234\r\n\
             ADR;TYPE=HOME:;;12 Lý Thường Kiệt\\, tầng 3;Hoàn Kiếm;Hà Nội;;Việt\r\n  Nam\r\n\
             BDAY:19480312\r\nORG:Công ty ABC;Phòng kế toán\r\nTITLE:Kế toán trưởng\r\n\
             NOTE:dòng 1\\ndòng 2\r\nPHOTO;ENCODING=b:AAAA\r\nEND:VCARD\r\n",
        );
        assert_eq!(read.len(), 1);
        assert_eq!(
            (read[0].kind, read[0].name.as_str()),
            (PartyKind::Person, "Nguyễn Văn An")
        );
        assert_eq!(
            facts(&read[0]),
            [
                ("phone", "+84 912 345 678"),
                ("fax", "024 1234"),
                (
                    "address.current",
                    "12 Lý Thường Kiệt, tầng 3, Hoàn Kiếm, Hà Nội, Việt Nam"
                ),
                ("birth.date", "12/03/1948"),
                ("employment.org", "Công ty ABC"),
                ("employment.title", "Kế toán trưởng"),
                ("note", "dòng 1\ndòng 2"),
            ]
        );
    }

    #[test]
    fn an_old_vcard_in_quoted_printable_is_read() {
        let read = read_vcards(
            "BEGIN:VCARD\nVERSION:2.1\nN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:=4E=67=75=79=E1=BB=85=\n=6E;=41=6E;;;\n\
             TEL;CELL:0912345678\nEND:VCARD\nBEGIN:VCARD\nORG:EVN Hà Nội\nTEL:19001288\nEND:VCARD\n\
             BEGIN:VCARD\nTEL:113\nEND:VCARD",
        );
        assert_eq!(read.len(), 2, "one card has no name");
        assert_eq!(read[0].name, "Nguyễn An");
        assert_eq!(
            (read[1].kind, read[1].name.as_str()),
            (PartyKind::Organization, "EVN Hà Nội")
        );
    }

    #[test]
    fn google_and_vietnamese_columns_are_recognised() {
        let read = read_csv(
            "First Name,Middle Name,Last Name,Phone 1 - Label,Phone 1 - Value,Organization Name,Birthday\n\
             An,Văn,Nguyễn,Mobile,0912345678 ::: 0987654321,Công ty ABC,1948-03-12\n",
        )
        .unwrap();
        assert_eq!(read[0].name, "Nguyễn Văn An");
        assert_eq!(
            facts(&read[0]),
            [
                ("birth.date", "1948-03-12"),
                ("name.middle", "Văn"),
                ("employment.org", "Công ty ABC"),
                ("phone", "0912345678"),
                ("phone", "0987654321"),
            ]
        );
        let read =
            read_csv("\u{feff}Tên tổ chức;Mã số thuế;Địa chỉ\nEVN;0100100079;\"Hà Nội; VN\"\n");
        let read = read.unwrap();
        assert_eq!(read[0].kind, PartyKind::Organization);
        assert_eq!(
            facts(&read[0]),
            [
                ("id.tax", "0100100079"),
                ("address.head_office", "Hà Nội; VN")
            ]
            .into_iter()
            .rev()
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
        );
        assert!(read_csv("a,b\n1,2\n").is_err());
    }

    #[test]
    fn dates_without_a_year_keep_their_day() {
        assert_eq!(vcard_date("--0312"), "12/03");
        assert_eq!(vcard_date("1948-03-12T00:00:00Z"), "12/03/1948");
        assert_eq!(vcard_date("1948"), "1948");
    }

    #[test]
    fn long_lines_fold_and_unfold() {
        let long = "NOTE:".to_string() + &"Tiếng Việt có dấu ".repeat(12);
        let folded = fold(&long);
        assert!(folded.lines().all(|l| l.len() <= 75));
        assert_eq!(unfold(&folded), [long]);
    }

    #[test]
    fn a_cell_never_becomes_a_formula() {
        assert_eq!(safe_cell("=HYPERLINK(1)".into()), "'=HYPERLINK(1)");
        assert_eq!(safe_cell("+84 912".into()), "+84 912");
        assert_eq!(safe_cell("-cmd".into()), "'-cmd");
    }
}
