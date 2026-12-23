//! Place names without a network: what place a pair of coordinates is in, and where an address
//! is. Built from the tables in `data` (see scripts/build-places.py), so the answers are as fine
//! as a Vietnamese commune or a town abroad, never a house.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Read;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;
use utoipa::ToSchema;

pub mod geocoder;
pub mod tiles;

pub const VIETNAM: &str = "VN";
/// Farther than this from every known place, coordinates are out at sea or in the wild.
const NEAR_KM: f64 = 60.0;

/// How exactly an address could be placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Precision {
    /// The address itself: set by hand or found by the geocoder.
    Exact,
    /// Somewhere in this street, found by the geocoder.
    Street,
    /// Somewhere in this commune, district or town.
    Town,
    /// Somewhere in this province.
    Region,
}

/// A place by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct Place {
    pub name: String,
    /// The province it is in, in Vietnam.
    pub region: Option<String>,
    /// ISO 3166 code of the country.
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

impl Place {
    /// The name as one line, without the country.
    pub fn label(&self) -> String {
        match &self.region {
            Some(region) if *region != self.name => format!("{}, {region}", self.name),
            _ => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Commune,
    District,
    Town,
    City,
    Province,
}

struct Entry {
    kind: Kind,
    name: String,
    region: Option<String>,
    country: String,
    lat: f64,
    lon: f64,
}

impl Entry {
    fn place(&self) -> Place {
        Place {
            name: self.name.clone(),
            region: self.region.clone(),
            country: self.country.clone(),
            lat: self.lat,
            lon: self.lon,
        }
    }
}

struct Gazetteer {
    entries: Vec<Entry>,
    /// Plain name to entries, best first: a commune before a town, a large city before a small.
    by_name: HashMap<String, Vec<usize>>,
    /// Plain names of the communes there were before July 2025, with their district, to the
    /// commune each is in now.
    former: HashMap<String, Vec<(String, usize)>>,
}

fn unpacked(data: &[u8]) -> String {
    let mut text = String::new();
    flate2::read::GzDecoder::new(data)
        .read_to_string(&mut text)
        .expect("the table is valid");
    text
}

static GAZETTEER: LazyLock<Gazetteer> = LazyLock::new(|| {
    let cities = unpacked(include_bytes!("data/cities.tsv.gz"));
    let vietnam = include_str!("data/vietnam.tsv").lines().map(|line| {
        let cells: Vec<&str> = line.split('\t').collect();
        let kind = match cells[0] {
            "commune" => Kind::Commune,
            "district" => Kind::District,
            "town" => Kind::Town,
            _ => Kind::Province,
        };
        entry(kind, cells[1], Some(cells[2]), VIETNAM, cells[3], cells[4])
    });
    let world = cities.lines().map(|line| {
        let cells: Vec<&str> = line.split('\t').collect();
        entry(Kind::City, cells[0], None, cells[1], cells[2], cells[3])
    });
    let entries: Vec<Entry> = vietnam.chain(world).collect();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        by_name.entry(plain(&e.name)).or_default().push(i);
        // "Lâm Viên - Đà Lạt" is also found by either name.
        for part in e.name.split(" - ").filter(|_| e.name.contains(" - ")) {
            by_name.entry(plain(part)).or_default().push(i);
        }
    }
    for list in by_name.values_mut() {
        list.sort_by_key(|&i| (entries[i].kind, i));
    }
    let mut former: HashMap<String, Vec<(String, usize)>> = HashMap::new();
    for line in unpacked(include_bytes!("data/former.tsv.gz")).lines() {
        let cells: Vec<&str> = line.split('\t').collect();
        let now = cells[2].parse().expect("a line of vietnam.tsv");
        let (_, name) = unit(cells[0]);
        former.entry(name).or_default().push((plain(cells[1]), now));
    }
    Gazetteer {
        entries,
        by_name,
        former,
    }
});

impl Gazetteer {
    /// Entries called `name`, best first.
    fn named<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a Entry> + use<'a> {
        let found = self.by_name.get(alias(name)).into_iter().flatten();
        found.map(|&i| &self.entries[i])
    }

    /// Where the commune once called `name` is now: the one of a district that comes `after` it
    /// in the address, else the only one there was in the province.
    fn formerly(
        &self,
        name: &str,
        after: &[(Unit, String)],
        region: Option<&str>,
    ) -> Option<&Entry> {
        let of_name = self.former.get(name)?;
        let inside = |i: usize| region.is_none_or(|r| self.entries[i].region.as_deref() == Some(r));
        let known = of_name.iter().filter(|(_, i)| inside(*i));
        let told: Vec<usize> = known
            .clone()
            .filter(|(district, _)| after.iter().any(|(_, part)| part == district))
            .map(|(_, i)| *i)
            .collect();
        let only = match (told.as_slice(), region) {
            ([one], _) => Some(*one),
            ([], Some(_)) => {
                let all: Vec<usize> = known.map(|(_, i)| *i).collect();
                (all.len() == 1).then(|| all[0])
            }
            _ => None,
        };
        only.map(|i| &self.entries[i])
    }

    /// The only place of this name in Vietnam, or the largest city of it elsewhere.
    fn unmistakable(&self, name: &str) -> Option<&Entry> {
        let only = |kinds: &[Kind]| {
            let mut of_kind = self.named(name).filter(|e| kinds.contains(&e.kind));
            let first = of_kind.next()?;
            of_kind.next().is_none().then_some(first)
        };
        only(&[Kind::Town, Kind::District])
            .or_else(|| only(&[Kind::Commune]))
            .or_else(|| self.named(name).find(|e| e.kind == Kind::City))
    }
}

fn entry(
    kind: Kind,
    name: &str,
    region: Option<&str>,
    country: &str,
    lat: &str,
    lon: &str,
) -> Entry {
    Entry {
        kind,
        name: name.to_string(),
        region: region.map(str::to_string),
        country: country.to_string(),
        lat: lat.parse().expect("latitude"),
        lon: lon.parse().expect("longitude"),
    }
}

/// `text` in lower case without accents or punctuation, words one space apart.
pub fn plain(text: &str) -> String {
    let folded: String = text
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'đ' | 'ð' => 'd',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether these can be the coordinates of something: 0,0 is what a camera without a fix writes.
pub fn is_position(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && lat.abs() <= 90.0
        && lon.abs() <= 180.0
        && (lat, lon) != (0.0, 0.0)
}

/// Kilometres between two positions.
pub fn distance_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat1, lat2) = (a.0.to_radians(), b.0.to_radians());
    let (dlat, dlon) = (lat2 - lat1, (b.1 - a.1).to_radians());
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * 6371.0 * h.sqrt().min(1.0).asin()
}

/// The known place nearest to a position.
pub fn near(lat: f64, lon: f64) -> Option<Place> {
    if !is_position(lat, lon) {
        return None;
    }
    GAZETTEER
        .entries
        .iter()
        // Towns of Vietnam lie in communes, and provinces are not places one stands in.
        .filter(|e| matches!(e.kind, Kind::Commune | Kind::City))
        .map(|e| (distance_km((lat, lon), (e.lat, e.lon)), e))
        .filter(|(km, _)| *km <= NEAR_KM)
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal))
        .map(|(_, e)| e.place())
}

/// Places whose name starts with `query`, then those that contain it.
pub fn suggest(query: &str, limit: usize) -> Vec<Place> {
    let wanted = plain(query);
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, usize)> = GAZETTEER
        .by_name
        .iter()
        .filter(|(name, _)| name.contains(&wanted))
        .flat_map(|(name, ids)| ids.iter().map(|&i| (!name.starts_with(&wanted), i)))
        .collect();
    found.sort_unstable_by_key(|&(inside, i)| (inside, i));
    let mut places: Vec<Place> = Vec::new();
    for (_, i) in found {
        let place = GAZETTEER.entries[i].place();
        if !places.iter().any(|p| p.label() == place.label()) {
            places.push(place);
        }
        if places.len() == limit {
            break;
        }
    }
    places
}

/// What an address says it is, by the word in front of the name.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    Street,
    Commune,
    /// Or a province: larger than a commune.
    District,
    Unmarked,
}

/// Words in front of the names of streets, hamlets and houses, which are not in the tables.
const STREET: [&str; 19] = [
    "duong", "pho", "ngo", "ngach", "hem", "so", "so nha", "nha", "thon", "to", "khu", "ap", "ban",
    "xom", "lo", "tang", "toa", "toa nha", "chung cu",
];
/// Words in front of the names of communes and of larger units, longest first.
const COMMUNE: [&str; 8] = ["thi tran", "dac khu", "phuong", "tt", "xa", "p", "x", "t"];
const DISTRICT: [&str; 11] = [
    "thanh pho",
    "thi xa",
    "huyen",
    "tinh",
    "quan",
    "tp",
    "tx",
    "q",
    "h",
    "city",
    "province",
];

fn unit(part: &str) -> (Unit, String) {
    let plain = plain(part);
    let after = |word: &&str| {
        plain
            .strip_prefix(*word)
            .and_then(|rest| rest.strip_prefix(' '))
            .map(str::to_string)
    };
    if STREET.iter().any(|w| after(w).is_some()) || plain.starts_with(|c: char| c.is_ascii_digit())
    {
        return (Unit::Street, plain);
    }
    // "Quận 1", "Q.1" and "Q1" are names of their own.
    let district = plain.strip_prefix("quan").or(plain.strip_prefix('q'));
    if let Some(number) = district.map(str::trim).and_then(|n| n.parse::<u8>().ok()) {
        return (Unit::District, format!("quan {number}"));
    }
    let ward = plain.strip_prefix("phuong").or(plain.strip_prefix('p'));
    if let Some(number) = ward.map(str::trim).and_then(|n| n.parse::<u8>().ok()) {
        return (Unit::Commune, number.to_string());
    }
    if let Some(name) = COMMUNE.iter().find_map(after) {
        return (Unit::Commune, name);
    }
    match DISTRICT.iter().find_map(after) {
        Some(name) => (Unit::District, name),
        None => (Unit::Unmarked, plain),
    }
}

/// The street or building an address begins with; `None` when it begins with a commune or
/// something larger, which the tables place as well as anybody.
pub fn street(address: &str) -> Option<&str> {
    let (first, _) = address.split_once([',', ';', '\n'])?;
    let is_finer = match unit(first) {
        (Unit::Street, _) => true,
        (Unit::Unmarked, name) => {
            !name.is_empty()
                && !GAZETTEER.former.contains_key(&name)
                && GAZETTEER.named(&name).next().is_none()
        }
        _ => false,
    };
    is_finer.then(|| first.trim())
}

/// Where an address is, as finely as its commune, district, town or province tells.
pub fn locate(address: &str) -> Option<(Place, Precision)> {
    if let Some((lat, lon)) = coordinates(address) {
        let place = near(lat, lon);
        let named = place.map_or_else(|| address.trim().to_string(), |p| p.label());
        let place = Place {
            name: named,
            region: None,
            country: String::new(),
            lat,
            lon,
        };
        return Some((place, Precision::Exact));
    }
    let parts: Vec<(Unit, String)> = address
        .split([',', ';', '\n'])
        .flat_map(|part| part.split(" - "))
        .map(unit)
        .filter(|(_, name)| !name.is_empty() && name != "viet nam" && name != "vietnam")
        .collect();
    let gazetteer = &*GAZETTEER;
    // The province is the last thing an address says, and tells the many Tân Phús apart.
    let province = parts.iter().enumerate().rev().find_map(|(i, (_, name))| {
        let mut named = gazetteer.named(name);
        named.find(|e| e.kind == Kind::Province).map(|e| (i, e))
    });
    let inner = province.map_or(parts.len(), |(at, _)| at);
    let region = province.and_then(|(_, e)| e.region.as_deref());
    let units = parts[..inner].iter().enumerate();
    let units = units.filter(|(_, (unit, _))| *unit != Unit::Street);
    let commune = units.clone().find_map(|(at, (unit, name))| {
        let now = |name: &str| {
            let mut named = gazetteer.named(name);
            named.find(|e| e.kind != Kind::Province && e.region.as_deref() == region)
        };
        // The district Vụ Bản is not the commune Vũ Bản that used to be.
        let could_be_gone = *unit != Unit::District;
        could_be_gone
            .then(|| gazetteer.formerly(name, &parts[at + 1..], region))
            .flatten()
            .or_else(|| region.and_then(|_| now(name)))
    });
    if let Some(entry) = commune {
        return Some((entry.place(), Precision::Town));
    }
    if let Some((_, province)) = province {
        return Some((province.place(), Precision::Region));
    }
    let mut from_the_end = units.rev();
    let known = from_the_end.find_map(|(_, (_, name))| gazetteer.unmistakable(name))?;
    Some((known.place(), Precision::Town))
}

/// Other spellings of the province names.
fn alias(name: &str) -> &str {
    match name {
        "hcm" | "tphcm" | "tp hcm" | "hcmc" | "ho chi minh city" => "ho chi minh",
        "hn" | "hanoi" => "ha noi",
        "haiphong" => "hai phong",
        "danang" => "da nang",
        "hue" | "tt hue" => "hue",
        "brvt" | "vung tau ba ria" => "ba ria vung tau",
        "dak lak" | "dac lac" | "daklak" | "darlac" => "dak lak",
        "dak nong" | "dac nong" => "dak nong",
        other => other,
    }
}

/// "21.0285, 105.8542" and the like.
pub fn coordinates(text: &str) -> Option<(f64, f64)> {
    let mut numbers = text
        .split([',', ' ', ';'])
        .filter(|part| !part.is_empty())
        .map(|part| part.trim_end_matches('°').parse::<f64>().ok());
    let (lat, lon) = (numbers.next()??, numbers.next()??);
    (numbers.next().is_none() && text.contains('.') && is_position(lat, lon)).then_some((lat, lon))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(address: &str) -> (String, Precision) {
        let (place, precision) = locate(address).unwrap_or_else(|| panic!("{address}: not found"));
        (place.label(), precision)
    }

    #[test]
    fn coordinates_are_named_by_the_nearest_place() {
        let at = |lat, lon| near(lat, lon).map(|p| (p.label(), p.country));
        let some = |label: &str, country: &str| Some((label.to_string(), country.to_string()));
        assert_eq!(at(21.0287, 105.8523), some("Hoàn Kiếm, Hà Nội", "VN"));
        assert_eq!(at(22.3364, 103.8438), some("Sa Pa, Lào Cai", "VN"));
        assert_eq!(at(48.8584, 2.2945).unwrap().1, "FR");
        assert_eq!(at(35.6595, 139.7005).unwrap().1, "JP");
        // The middle of the Pacific, no fix, and no such place.
        assert_eq!(at(0.0, -140.0), None);
        assert_eq!(at(0.0, 0.0), None);
        assert_eq!(at(f64::NAN, 105.0), None);
    }

    #[test]
    fn addresses_are_placed_by_their_smallest_known_part() {
        for (address, label) in [
            ("12 Lý Thường Kiệt, Hoàn Kiếm, Hà Nội", "Hoàn Kiếm, Hà Nội"),
            (
                "Số 5 ngõ 12, phường Trúc Bạch, quận Ba Đình, TP. Hà Nội, Việt Nam",
                "Ba Đình, Hà Nội",
            ),
            // Communes that are gone since July 2025.
            (
                "268 Lý Thường Kiệt, P.6, Q.10, TP.HCM",
                "Diên Hồng, Hồ Chí Minh",
            ),
            ("Phường 14, Quận 8, TP.HCM", "Phú Định, Hồ Chí Minh"),
            ("xã Cộng Hòa, huyện Vụ Bản, Nam Định", "Minh Tân, Ninh Bình"),
            // No such commune: the district decides.
            ("xã Quang Minh, huyện Vụ Bản, Nam Định", "Vụ Bản, Ninh Bình"),
            (
                "45 Lê Lợi, Quận 1, Thành phố Hồ Chí Minh",
                "Quận 1, Hồ Chí Minh",
            ),
            ("Thị trấn Sa Pa, tỉnh Lào Cai", "Sa Pa, Lào Cai"),
            // Both Hà Đông: the province decides.
            ("Hà Đông, Hà Nội", "Hà Đông, Hà Nội"),
            ("xã Hà Đông, Hải Phòng", "Hà Đông, Hải Phòng"),
            (
                "22 Trần Phú - Đà Lạt - Lâm Đồng",
                "Lâm Viên - Đà Lạt, Lâm Đồng",
            ),
        ] {
            assert_eq!(
                found(address),
                (label.to_string(), Precision::Town),
                "{address}"
            );
        }
        assert_eq!(found("Nam Định").1, Precision::Region);
        assert_eq!(found("tỉnh Hà Tây").0, "Hà Tây, Hà Nội");
        assert_eq!(found("phố cổ, Hội An").0, "Hội An, Đà Nẵng");
        assert_eq!(found("10 Downing Street, London, UK").0, "London");
    }

    #[test]
    fn what_no_part_tells_is_not_guessed() {
        assert_eq!(locate(""), None);
        assert_eq!(locate("Việt Nam"), None);
        assert_eq!(locate("nhà bác Tư"), None);
        // A street named after a place is not that place.
        assert_eq!(locate("đường Hà Nội"), None);
        // One of several communes of the name.
        assert_eq!(locate("xã Tân Phú"), None);
    }

    #[test]
    fn written_coordinates_are_taken_as_they_are() {
        let (place, precision) = locate("21.0287, 105.8523").unwrap();
        assert_eq!(
            (place.lat, place.lon, precision),
            (21.0287, 105.8523, Precision::Exact)
        );
        assert_eq!(coordinates("12, 34"), None);
        assert_eq!(coordinates("95.5, 200.1"), None);
    }

    #[test]
    fn places_are_suggested_by_the_start_of_their_name_first() {
        let names: Vec<String> = suggest("hoi an", 5).iter().map(Place::label).collect();
        assert!(names[0].starts_with("Hội An"), "{names:?}");
        assert!(suggest("paris", 3).iter().any(|p| p.country == "FR"));
        assert!(suggest(" ", 5).is_empty());
    }
}
