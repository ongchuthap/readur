//! What can be told about a picture without understanding it: whether it is a paper, and when it
//! was taken by the name of its file.

use std::sync::LazyLock;

use chrono::{NaiveDate, NaiveDateTime};
use image::imageops::FilterType;
use image::DynamicImage;
use regex::Regex;

/// Readable words that make a picture a paper, whatever it looks like.
pub const PAPER_WORDS: i32 = 25;
/// Side the picture is judged at.
const SIDE: u32 = 400;
/// Shares of a scanned or photographed page that are background and edges of letters.
const MIN_BACKGROUND: f64 = 0.5;
const MIN_EDGES: f64 = 0.03;

/// Whether the picture is a page: mostly one bright, colourless background with fine dark marks.
/// Snow and white walls have the first and not the second.
pub fn is_paper(picture: &DynamicImage) -> bool {
    let small = picture.resize(SIDE, SIDE, FilterType::Triangle).to_rgb8();
    let (width, height) = small.dimensions();
    if width < 16 || height < 16 {
        return false;
    }
    let mut background = 0u32;
    let mut edges = 0u32;
    for y in 0..height {
        let mut before = None;
        for x in 0..width {
            let [r, g, b] = small.get_pixel(x, y).0;
            let (low, high) = (r.min(g).min(b), r.max(g).max(b));
            if low >= 150 && high - low <= 45 {
                background += 1;
            }
            let light = i32::from(low) + i32::from(high);
            if before.is_some_and(|b: i32| (b - light).abs() > 70) {
                edges += 1;
            }
            before = Some(light);
        }
    }
    let pixels = f64::from(width * height);
    f64::from(background) / pixels >= MIN_BACKGROUND && f64::from(edges) / pixels >= MIN_EDGES
}

/// The time phones, cameras and chat apps put into names: IMG_20240515_143022.jpg,
/// "WhatsApp Image 2024-05-15 at 14.30.22.jpeg", Screenshot_2024-05-15-14-30-22.png.
pub fn time_in_name(name: &str) -> Option<NaiveDateTime> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?:^|\D)((?:19|20)\d{2})([-_.]?)(\d{2})[-_.]?(\d{2})(?:(?:[-_. T]+|\s+at\s+|\s+lúc\s+)(\d{2})[-_.:]?(\d{2})(?:[-_.:]?(\d{2}))?\d{0,3})?(?:\D|$)",
        )
        .expect("valid pattern")
    });
    let found = TIME.captures(name)?;
    let part = |i: usize| found.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let year = i32::try_from(part(1)?).ok()?;
    let day = NaiveDate::from_ymd_opt(year, part(3)?, part(4)?)?;
    let clock = part(5).zip(part(6)).and_then(|(hour, minute)| {
        day.and_hms_opt(hour, minute, part(7).unwrap_or_default().min(59))
    });
    clock.or_else(|| day.and_hms_opt(12, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    /// A page of lines of letter-sized strokes.
    fn page(background: [u8; 3]) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(800, 1100, |x, y| {
            let on_line = y % 30 < 14 && (60..740).contains(&x) && y > 60 && y < 1000;
            let in_stroke = (x / 5) % 3 == 0 && (x / 60) % 7 != 3;
            Rgb(if on_line && in_stroke {
                [40, 40, 45]
            } else {
                background
            })
        }))
    }

    #[test]
    fn pages_are_papers() {
        assert!(is_paper(&page([250, 250, 250])));
        // Photographed under a lamp.
        assert!(is_paper(&page([215, 208, 190])));
    }

    #[test]
    fn views_are_not() {
        // Sky over grass.
        let view = RgbImage::from_fn(600, 400, |x, y| {
            let noise = ((x * 7 + y * 13) % 23) as u8;
            Rgb(if y < 200 {
                [120 + noise, 170 + noise, 230]
            } else {
                [50 + noise, 120 + noise, 40]
            })
        });
        assert!(!is_paper(&DynamicImage::ImageRgb8(view)));
        // Fog, a wall, snow: bright, and nothing written on it.
        let fog = RgbImage::from_fn(600, 400, |_, y| Rgb([200 + (y / 10) as u8; 3]));
        assert!(!is_paper(&DynamicImage::ImageRgb8(fog)));
        assert!(!is_paper(&DynamicImage::new_rgb8(1, 1)));
    }

    #[test]
    fn names_tell_the_time() {
        for (name, time) in [
            ("IMG_20240515_143022.jpg", "2024-05-15 14:30:22"),
            ("PXL_20240515_143022123.jpg", "2024-05-15 14:30:22"),
            ("IMG_20240515_143022_1.jpg", "2024-05-15 14:30:22"),
            ("Screenshot_2024-05-15-14-30-22.png", "2024-05-15 14:30:22"),
            (
                "WhatsApp Image 2024-05-15 at 14.30.22.jpeg",
                "2024-05-15 14:30:22",
            ),
            ("2024-05-15 14.30.jpg", "2024-05-15 14:30:00"),
            ("Tết 1987-02-01.tif", "1987-02-01 12:00:00"),
            ("IMG-20240515-WA0003.jpg", "2024-05-15 12:00:00"),
        ] {
            let found = time_in_name(name).map(|t| t.to_string());
            assert_eq!(found.as_deref(), Some(time), "{name}");
        }
        for name in [
            "IMG_1234.HEIC",
            "DSC02024.jpg",
            "20241399.jpg",
            "0912345678.jpg",
            "120240515.jpg",
        ] {
            assert_eq!(time_in_name(name), None, "{name}");
        }
    }
}
