//! Accounts in address books. Phones and mail programs write them in several ways, and the files
//! of password managers, which look much alike, are not read at all.

use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;

use super::{unescape, Entry, Property, SEPARATOR};
use crate::db::parties::StoredFact;
use crate::models::parties::FactInput;
use crate::models::party_accounts::{AccountDetails, AccountState};
use crate::parties::accounts;
use crate::parties::catalogue::PartyKind;
use crate::parties::links::{self, Link};
use crate::parties::privacy::exposure;
use crate::parties::recognise::linked_account;
use crate::parties::services::{self, Service};
use crate::utils::accents::plain_words;

/// Parameters that say where a number is used, not whose service it is.
const PLACES: [&str; 8] = [
    "home", "work", "pref", "internet", "other", "cell", "mobile", "personal",
];
/// Columns with the number of a bank account, its bank and its holder, in plain words.
const ACCOUNT_COLUMNS: [&str; 6] = [
    "stk",
    "so tai khoan",
    "so tk",
    "tai khoan ngan hang",
    "tknh",
    "bank account",
];
const BANK_COLUMNS: [&str; 4] = ["ngan hang", "ten ngan hang", "bank", "bank name"];
const HOLDER_COLUMNS: [&str; 3] = ["chu tai khoan", "ten tai khoan", "account holder"];

fn account(service: Option<&Service>, value: &str) -> FactInput {
    FactInput {
        field: "account".into(),
        service: service.map(|s| s.key.clone()),
        value: Some(value.trim().into()).filter(|v: &String| !v.is_empty()),
        ..FactInput::default()
    }
}

/// The account of a vCard property; `label` is what an iPhone calls it.
pub(super) fn from_vcard(p: &Property, label: Option<&str>) -> Option<FactInput> {
    let text = p.text();
    let named_by_property = p.name.strip_prefix("X-");
    let field = match p.name.as_str() {
        "URL" => {
            let url = links::first_in(&text)?;
            let Link::Account(service, _) = links::read(&url, None) else {
                return None;
            };
            return Some(account(Some(service), &text));
        }
        "IMPP" => "messaging",
        "SOCIALPROFILE" | "X-SOCIALPROFILE" => "social_profile",
        _ if named_by_property.and_then(services::named).is_some() => "messaging",
        _ => return None,
    };
    let (scheme, address) = match text.split_once(':') {
        Some((scheme, rest))
            if !rest.starts_with("//") && !scheme.contains(char::is_whitespace) =>
        {
            let address = rest.split('?').next().unwrap_or(rest);
            (Some(scheme.to_string()), unescape(address))
        }
        _ => (None, text.clone()),
    };
    let types = ["SERVICE-TYPE", "X-SERVICE-TYPE", "TYPE"];
    let said: Vec<String> = types
        .iter()
        .flat_map(|name| p.values_of(name))
        .chain(label.map(str::to_string))
        .filter(|name| !PLACES.contains(&name.to_lowercase().as_str()))
        .collect();
    let service = said
        .iter()
        .map(String::as_str)
        .chain(named_by_property.filter(|_| field == "messaging"))
        .chain(scheme.as_deref())
        .find_map(services::named);
    let user = ["X-USER", "USERNAME"]
        .iter()
        .flat_map(|name| p.values_of(name))
        .next();
    // A link says more exactly whose it is than the card: "Zalo" may be a shop's page there.
    let linked = links::first_in(&address).filter(|_| user.is_none());
    let by_link = linked.is_some_and(|url| matches!(links::read(&url, None), Link::Account(..)));
    Some(FactInput {
        field: field.into(),
        issuer: said.into_iter().next().filter(|_| service.is_none()),
        ..account(service.filter(|_| !by_link), &user.unwrap_or(address))
    })
}

/// Leaves out accounts that a card has twice, as it does when it is written for old and new
/// programs.
pub(super) fn once_each(facts: Vec<FactInput>) -> Vec<FactInput> {
    let mut seen = HashSet::new();
    facts
        .into_iter()
        .filter(|f| {
            let read = accounts::read(f.service.as_deref(), None, f.value.as_deref());
            let known = read
                .ok()
                .and_then(|a| Some((&a.service?.key, a.identity?.norm)));
            known.is_none_or(|account| seen.insert(account))
        })
        .collect()
}

/// The lines of a vCard for an account: the standard one, and the one iPhones read. Address books
/// are handed on, so money accounts and whatever is hidden never go into one.
pub(super) fn to_vcard(kind: PartyKind, f: &StoredFact) -> Vec<String> {
    let service = f.service.as_deref().and_then(services::service);
    let in_use = f.details.as_ref().is_none_or(|d| {
        !matches!(
            d.state,
            Some(AccountState::Closed | AccountState::Compromised | AccountState::Memorial)
        )
    });
    let shared = matches!(f.field.as_str(), "messaging" | "social_profile")
        && exposure(kind, &f.field, f.service.as_deref()).is_open();
    let Some(service) = service.filter(|_| in_use && shared) else {
        return Vec::new();
    };
    let Some(identity) = service.identify(&f.value) else {
        return Vec::new();
    };
    // A quoted parameter cannot hold a quote or a line break
    let quoted = |v: &str| v.replace(['"', '\r', '\n'], " ");
    let (name, user) = (quoted(&service.name), quoted(&identity.text));
    let address = service.address(&identity);
    let standard = if f.field == "messaging" {
        "IMPP"
    } else {
        "SOCIALPROFILE"
    };
    let uri = address.unwrap_or_else(|| format!("x-apple:{}", urlencoding::encode(&identity.text)));
    vec![
        format!("{standard};SERVICE-TYPE=\"{name}\";USERNAME=\"{user}\":{uri}"),
        format!(
            "X-SOCIALPROFILE;type={};x-user=\"{user}\":{uri}",
            service.key
        ),
    ]
}

/// The accounts in columns of a spreadsheet named after a service, in Google's pairs of a label
/// and a value, in a column of account numbers beside one of banks, and behind links.
pub(super) fn from_columns(cells: &BTreeMap<&str, &str>) -> Vec<FactInput> {
    let named = |names: &[&str]| {
        let found = cells
            .iter()
            .find(|(header, _)| names.contains(&&*plain_words(header)));
        found.map_or_else(Vec::new, |(_, cell)| values(cell))
    };
    let (banks, holders) = (named(&BANK_COLUMNS), named(&HOLDER_COLUMNS));
    let mut found = Vec::new();
    for (header, cell) in cells {
        let label = header.strip_suffix("value").and_then(|start| {
            let names = ["label", "service", "type"].map(|end| format!("{start}{end}"));
            names
                .iter()
                .find_map(|name| cells.get(name.as_str()).copied())
        });
        let is_pair = ["custom field ", "im "]
            .iter()
            .any(|start| header.starts_with(start));
        let name = match label.filter(|_| is_pair) {
            Some(label) => label,
            None => header,
        };
        if ACCOUNT_COLUMNS.contains(&&*plain_words(name)) {
            found.extend(values(cell).into_iter().enumerate().map(|(i, number)| {
                let holder = holders.get(i).map(|h| h.to_string());
                FactInput {
                    field: "bank_account".into(),
                    issuer: banks.get(i).or(banks.first()).map(|b| b.to_string()),
                    details: holder.map(|holder| AccountDetails {
                        holder: Some(holder),
                        ..AccountDetails::default()
                    }),
                    ..account(None, number)
                }
            }));
        } else if let Some(service) = services::named(name) {
            found.extend(values(cell).into_iter().map(|v| account(Some(service), v)));
        } else if cell.starts_with("http") {
            let linked = values(cell).into_iter();
            found.extend(linked.filter_map(|v| Some(account(Some(linked_account(v)?.0), v))));
        }
    }
    found
}

fn values(cell: &str) -> Vec<&str> {
    let values = cell.split(SEPARATOR.trim()).map(str::trim);
    values.filter(|v| !v.is_empty()).collect()
}

/// The contacts in a Telegram Desktop export.
pub fn read_telegram(text: &str) -> Result<Vec<Entry>, String> {
    #[derive(Deserialize)]
    struct Export {
        contacts: Contacts,
    }
    #[derive(Deserialize)]
    struct Contacts {
        list: Vec<Contact>,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Contact {
        user_id: i64,
        first_name: String,
        last_name: String,
        phone_number: String,
    }
    let export: Export = serde_json::from_str(text)
        .map_err(|_| "The file is not a Telegram export with contacts (result.json)")?;
    let telegram = services::service("telegram");
    let entries = export.contacts.list.into_iter().filter_map(|c| {
        let name = format!("{} {}", c.last_name, c.first_name)
            .trim()
            .to_string();
        let phone = c.phone_number.trim();
        let mut facts = Vec::new();
        if !phone.is_empty() {
            facts.push(super::fact("phone", phone));
        }
        if !phone.is_empty() || c.user_id != 0 {
            facts.push(FactInput {
                number: Some(c.user_id.to_string()).filter(|_| c.user_id != 0),
                ..account(telegram, phone)
            });
        }
        (!name.is_empty()).then_some(Entry {
            kind: PartyKind::Person,
            name,
            facts,
        })
    });
    Ok(entries.collect())
}

/// Whether a file comes from a password manager: a spreadsheet with a column of passwords, or
/// its own XML or JSON.
pub fn is_password_file(text: &str) -> bool {
    let start = text.trim_start_matches('\u{feff}').trim_start();
    if start.starts_with('<') {
        return ["<KeePassFile", "<pwlist", "<Key>Password</Key>"]
            .iter()
            .any(|tag| text.contains(tag));
    }
    if start.starts_with(['{', '[']) {
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        return [
            "\"password\":",
            "\"totp\":",
            "\"otpauth\":",
            "\"encKeyValidation",
        ]
        .iter()
        .any(|key| compact.contains(key));
    }
    let header = start.lines().next().unwrap_or_default().to_lowercase();
    let secret = [
        "password",
        "passwd",
        "mat khau",
        "otpauth",
        "totp",
        "otpsecret",
        "one time password",
    ];
    let columns = header.split([',', ';', '\t']).map(plain_words);
    columns.into_iter().any(|column| {
        secret.contains(&column.as_str())
            || column.ends_with(" password")
            || column.ends_with(" totp")
    })
}

#[cfg(test)]
mod tests {
    use super::super::{read_csv, read_vcards};
    use super::*;
    use crate::parties::facts::NewFact;

    /// `(field, service, value compared by)` of the accounts of an entry.
    fn told(entry: &Entry) -> Vec<(String, String, String)> {
        let facts = entry.facts.iter().cloned();
        facts
            .filter_map(|f| {
                let fact = NewFact::read(entry.kind, f).unwrap();
                Some((fact.field, fact.service?, fact.norm.unwrap_or_default()))
            })
            .collect()
    }

    fn all(expected: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
        let owned = expected.iter();
        owned
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect()
    }

    #[test]
    fn accounts_in_a_vcard_keep_their_service_and_user_name() {
        let read = read_vcards(
            "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Nguyễn Văn An\r\n\
             X-SOCIALPROFILE;type=facebook;x-user=An.Nguyen:http://www.facebook.com/An.Nguyen\r\n\
             IMPP;X-SERVICE-TYPE=Skype;type=HOME;type=pref:skype:an.nguyen?chat\r\n\
             IMPP;SERVICE-TYPE=\"Zalo\";USERNAME=\"0900000001\":https://zalo.me/0900000001\r\n\
             item1.IMPP;X-SERVICE-TYPE=OtherService:x-apple:0900000002\r\n\
             item1.X-ABLabel:Viber\r\n\
             SOCIALPROFILE;SERVICE-TYPE=\"Facebook\";USERNAME=\"an.nguyen\":https://www.facebook.com/an.nguyen\r\n\
             X-ZALO:0900 000 001\r\n\
             URL:https://www.tiktok.com/@an.nguyen_85\r\nURL:https://example.com\r\n\
             END:VCARD\r\n",
        );
        assert_eq!(
            told(&read[0]),
            all(&[
                ("social_profile", "facebook", "annguyen"),
                ("messaging", "skype", "an.nguyen"),
                ("messaging", "zalo", "0900000001"),
                ("messaging", "viber", "0900000002"),
                ("social_profile", "tiktok", "an.nguyen_85"),
            ])
        );
        let website = read[0].facts.iter().find(|f| f.field == "website").unwrap();
        assert_eq!(website.value.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn organisations_have_accounts_and_unknown_services_keep_their_name() {
        let read = read_vcards(
            "BEGIN:VCARD\nKIND:org\nFN:Tiệm bánh Sao Mai\n\
             IMPP;SERVICE-TYPE=Zalo:https://zalo.me/1234567890123456789\n\
             X-SOCIALPROFILE;type=nhomxom:x-apple:saomai\nEND:VCARD\n",
        );
        assert_eq!(read[0].kind, PartyKind::Organization);
        // Zalo's pages for shops are a service of their own, though the card says "Zalo".
        let shop = &told(&read[0])[0];
        assert_eq!((&*shop.0, &*shop.1), ("messaging", "zalo_oa"));
        let unknown = &read[0].facts[1];
        assert_eq!(unknown.issuer.as_deref(), Some("nhomxom"));
        assert_eq!(unknown.value.as_deref(), Some("saomai"));
    }

    #[test]
    fn columns_named_after_services_are_accounts() {
        let read = read_csv(
            "Họ và tên,Zalo,Facebook,STK,Ngân hàng,Chủ tài khoản\n\
             Nguyễn Văn An,0900 000 001,https://www.facebook.com/an.nguyen,0011000012345,Vietcombank,NGUYEN VAN AN\n",
        )
        .unwrap();
        let mut accounts = told(&read[0]);
        accounts.sort();
        assert_eq!(
            accounts,
            all(&[
                ("bank_account", "vietcombank", "0011000012345"),
                ("messaging", "zalo", "0900000001"),
                ("social_profile", "facebook", "annguyen"),
            ])
        );
        let bank = read[0].facts.iter().find(|f| f.issuer.is_some()).unwrap();
        let holder = bank.details.as_ref().unwrap().holder.as_deref();
        assert_eq!(holder, Some("NGUYEN VAN AN"));

        let google = read_csv(
            "First Name,Last Name,Custom Field 1 - Label,Custom Field 1 - Value,Custom Field 2 - Label,Custom Field 2 - Value\n\
             An,Nguyễn,Zalo,0900000001,Cỡ giày,42\n",
        )
        .unwrap();
        assert_eq!(
            told(&google[0]),
            all(&[("messaging", "zalo", "0900000001")])
        );
    }

    #[test]
    fn connections_of_linkedin_are_read_below_their_preamble() {
        let read = read_csv(
            "Notes:\n\"When exporting your connection data, you may notice, that some are missing.\"\n\n\
             First Name,Last Name,URL,Email Address,Company,Position,Connected On\n\
             An,Nguyen,https://www.linkedin.com/in/an-nguyen-1a2b3c,an@example.com,ABC,Accountant,12 Mar 2024\n",
        )
        .unwrap();
        assert_eq!(read[0].name, "Nguyen An");
        assert_eq!(
            told(&read[0]),
            all(&[("social_profile", "linkedin", "an-nguyen-1a2b3c")])
        );
        let fields: HashSet<&str> = read[0].facts.iter().map(|f| f.field.as_str()).collect();
        for field in ["email", "employment.org", "employment.title"] {
            assert!(fields.contains(field), "{field}");
        }
    }

    #[test]
    fn contacts_of_telegram_keep_their_number() {
        let read = read_telegram(
            r#"{"about": "x", "contacts": {"about": "y", "list": [
                {"user_id": 1234567890, "first_name": "An", "last_name": "Nguyễn Văn", "phone_number": "+84 900 000 001", "date": "2024-01-01T00:00:00"},
                {"user_id": 0, "first_name": "", "last_name": "", "phone_number": "0900000003"}
            ]}}"#,
        )
        .unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, "Nguyễn Văn An");
        assert_eq!(
            told(&read[0]),
            all(&[("messaging", "telegram", "0900000001")])
        );
        assert_eq!(read[0].facts[1].number.as_deref(), Some("1234567890"));
        assert!(read_telegram("{\"chats\": []}").is_err());
    }

    #[test]
    fn exports_of_password_managers_are_known() {
        for text in [
            "name,url,username,password,note\n",
            "\u{feff}url,username,password,totp,extra,name,grouping,fav\n",
            "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n",
            "\"Account\",\"Login Name\",\"Password\",\"Web Site\",\"Comments\"\n",
            "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\n",
            "Tên;Tài khoản;Mật khẩu\n",
            "{\"encrypted\": false, \"items\": [{\"login\": {\"username\": \"an\", \"password\": \"x\"}}]}",
            "<?xml version=\"1.0\"?>\n<KeePassFile><Root/></KeePassFile>",
        ] {
            assert!(is_password_file(text), "{text}");
        }
        for text in [
            "name,phone,note\nAn,0900000001,password manager\n",
            "Họ và tên,Zalo\n",
            "BEGIN:VCARD\nFN:An\nEND:VCARD\n",
            "{\"contacts\": {\"list\": []}}",
        ] {
            assert!(!is_password_file(text), "{text}");
        }
    }
}
