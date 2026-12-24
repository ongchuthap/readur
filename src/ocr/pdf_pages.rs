//! What each page of a PDF holds, and so how its text is read: a page's own text is exact and
//! costs nothing, while OCR takes seconds a page and makes mistakes, but also reads pictures.
//!
//! Everything here is a pure function of what poppler's tools print, so the rules can be tested
//! without a PDF.

use std::collections::HashSet;

/// Between the text of two pages when at least one of them was read by OCR.
pub(super) const PAGE_BREAK: &str = "\n\n--- Page Break ---\n\n";
/// A page with no more words than this may hold most of its text as drawn outlines.
const FEW_WORDS: usize = 5;
/// Pictures covering less of a page than this are logos, signatures and stamps.
const SMALL_PICTURES: f64 = 0.10;
/// Pictures covering this much of a page are a scan of it, and its text an earlier program's OCR.
const SCAN: f64 = 0.50;

/// One page as it is in the file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PdfPage {
    /// Its text layer.
    pub text: String,
    /// The part of the page its pictures cover, 0 to 1.
    pub picture_share: f64,
}

/// How a page's text is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reading {
    /// Its text layer is all there is.
    Layer,
    /// The text layer, and by OCR what its pictures say.
    LayerAndPictures,
    /// OCR; see [`PdfPage::layer_beats`].
    Ocr,
}

impl PdfPage {
    pub(super) fn reading(&self) -> Reading {
        let few = self.text.split_whitespace().nth(FEW_WORDS).is_none();
        if few || self.picture_share >= SCAN || is_garbled(&self.text) {
            Reading::Ocr
        } else if self.picture_share >= SMALL_PICTURES {
            Reading::LayerAndPictures
        } else {
            Reading::Layer
        }
    }

    /// Whether the text layer serves better than `ocr`, read from the whole page: when both say
    /// the same, the layer has no misread letters, and a page without pictures on which OCR finds
    /// hardly more than the layer has nothing else to read.
    pub(super) fn layer_beats(&self, ocr: &str) -> bool {
        if ocr.trim().is_empty() {
            return !self.text.trim().is_empty();
        }
        if is_garbled(&self.text) {
            return false;
        }
        let (layer, read) = (words(&self.text), words(ocr));
        let confirmed = read.iter().filter(|word| layer.contains(*word)).count();
        let nothing_more = self.picture_share == 0.0 && read.len() <= layer.len() * 2;
        !layer.is_empty() && (nothing_more || confirmed * 5 >= read.len() * 4)
    }

    /// The lines of `ocr` that the text layer does not have: the words in the pictures.
    pub(super) fn lines_in_pictures(&self, ocr: &str) -> String {
        let layer = words(&self.text);
        let new = |line: &&str| {
            let line = words(line);
            let known = line.iter().filter(|word| layer.contains(*word)).count();
            line.iter().any(|word| word.chars().count() > 2) && known * 2 < line.len()
        };
        ocr.lines().filter(new).collect::<Vec<_>>().join("\n")
    }
}

/// The different words of `text`, lower case and without punctuation around them.
fn words(text: &str) -> HashSet<String> {
    text.split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether a text layer cannot be read: its font does not say which letters it draws, or draws
/// Vietnamese letters over the codes of others (the TCVN3 and VNI fonts of older documents:
/// "Céng hoµ x· héi", "Coäng hoøa xaõ hoäi").
fn is_garbled(text: &str) -> bool {
    // Dots and lines that fill a table of contents or a form say nothing either way.
    let counts = |c: &char| !c.is_whitespace() && !".…_-".contains(*c);
    let visible = text.chars().filter(counts).count();
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
    let unknown = text.chars().filter(|c| is_unknown(*c)).count();
    let words = || {
        text.split_whitespace()
            .filter(|w| w.contains(char::is_alphabetic))
    };
    let old_font = words().filter(|word| is_old_vietnamese(word)).count();
    letters * 10 < visible * 3 || unknown * 10 > visible || old_font * 3 > words().count()
}

/// A character that stands for a glyph the font gives no letter for.
fn is_unknown(c: char) -> bool {
    matches!(c, '\u{fffd}' | '\u{e000}'..='\u{f8ff}') || (c.is_control() && !c.is_whitespace())
}

/// Whether a word looks typed in a TCVN3 font (signs or capitals with a mark inside words) or a
/// VNI one (a vowel followed by a letter with a mark that Vietnamese does not use). A word of
/// French or Dutch may look so too, but never a third of a text.
fn is_old_vietnamese(word: &str) -> bool {
    const TCVN3: &str = "\u{a8}\u{a9}\u{aa}\u{ab}\u{ac}\u{ad}\u{ae}\u{b5}\u{b6}\u{b7}\u{b8}\u{b9}\u{bb}\u{bc}\u{bd}\u{be}\u{d7}\u{f7}";
    const VNI: &str = "øûäïåöüëØÛÄÏÅÖÜË";
    let chars: Vec<char> = word.chars().collect();
    chars.windows(2).any(|pair| {
        let sign = |c: char| TCVN3.contains(c);
        (pair[0].is_alphabetic() && sign(pair[1]))
            // but not the micro sign of units
            || (sign(pair[0]) && pair[0] != 'µ' && pair[1].is_alphabetic())
            || (pair[0].is_lowercase() && pair[1].is_uppercase() && !pair[1].is_ascii())
            || ("aeiouyAEIOUYôöÔÖ".contains(pair[0]) && VNI.contains(pair[1]))
    })
}

/// The text layer of each page, from pdftotext, which ends every page with a form feed.
pub(super) fn split_layer(text: &str, pages: usize) -> Vec<String> {
    let mut parts: Vec<String> = text.split('\u{c}').map(|p| p.trim_end().into()).collect();
    parts.resize(pages, String::new());
    parts
}

/// The size of each page in square inches, from `pdfinfo -f 1 -l -1`; pages it does not name are
/// taken as A4.
pub(super) fn page_areas(info: &str, pages: usize) -> Vec<f64> {
    let mut areas = vec![595.0 * 842.0 / (72.0 * 72.0); pages];
    for line in info.lines() {
        // "Page    3 size:  595 x 842 pts (A4)"
        let fields: Vec<&str> = line.split_whitespace().collect();
        let ["Page", number, "size:", width, "x", height, ..] = fields[..] else {
            continue;
        };
        let parsed = (
            number.parse::<usize>(),
            width.parse::<f64>(),
            height.parse::<f64>(),
        );
        if let (Ok(number), Ok(width), Ok(height)) = parsed {
            if let Some(area) = areas.get_mut(number.wrapping_sub(1)) {
                *area = width * height / (72.0 * 72.0);
            }
        }
    }
    areas
}

/// The part of each page its pictures cover, from `pdfimages -list` and the pages' sizes.
pub(super) fn picture_shares(list: &str, areas: &[f64]) -> Vec<f64> {
    let mut covered = vec![0.0; areas.len()];
    for (page, area) in list.lines().skip(2).filter_map(picture) {
        if let Some(covered) = covered.get_mut(page.wrapping_sub(1)) {
            *covered += area;
        }
    }
    let share = |(covered, area): (f64, &f64)| (covered / area.max(1.0)).min(1.0);
    covered.into_iter().zip(areas).map(share).collect()
}

/// The page a listed picture is on, and its size there in square inches. Masks only shape another
/// picture; a stencil is a picture in one colour, as black and white scans are.
fn picture(line: &str) -> Option<(usize, f64)> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if !matches!(fields.get(2), Some(&"image" | &"stencil")) {
        return None;
    }
    // Counted from the end: a picture without an object of its own has one column less.
    let from_end = |n: usize| fields[fields.len() - n].parse::<f64>().ok();
    let (x_ppi, y_ppi) = (from_end(4)?, from_end(3)?);
    let width = fields[3].parse::<f64>().ok()? / x_ppi.max(1.0);
    let height = fields[4].parse::<f64>().ok()? / y_ppi.max(1.0);
    Some((fields[0].parse().ok()?, width * height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTRACT: &str = "Hợp đồng thuê nhà số 12 đường Láng, giá 5.000.000 đồng một tháng";

    fn page(text: &str, picture_share: f64) -> PdfPage {
        PdfPage {
            text: text.into(),
            picture_share,
        }
    }

    #[test]
    fn a_logo_does_not_send_a_page_of_text_to_ocr() {
        assert_eq!(page(CONTRACT, 0.0).reading(), Reading::Layer);
        assert_eq!(page(CONTRACT, 0.02).reading(), Reading::Layer);
        assert_eq!(page(CONTRACT, 0.3).reading(), Reading::LayerAndPictures);
    }

    #[test]
    fn scans_and_pages_with_hardly_any_text_are_read_by_ocr() {
        assert_eq!(page(CONTRACT, 1.0).reading(), Reading::Ocr);
        assert_eq!(page("", 0.0).reading(), Reading::Ocr);
        assert_eq!(page("Trang 3", 0.0).reading(), Reading::Ocr);
    }

    #[test]
    fn unreadable_layers_are_read_by_ocr() {
        for garbled in [
            "Céng hoµ x· héi chñ nghÜa ViÖt Nam §éc lËp Tù do H¹nh phóc",
            "Hîp ®ång thuª nhµ sè 12 ®êng L¸ng 5.000.000 3.000.000 2.000.000 1.000.000",
            "Coäng hoøa xaõ hoäi chuû nghóa Vieät Nam Ñoäc laäp Töï do Haïnh phuùc",
            "\u{e001}\u{e002} \u{e003}\u{e004} \u{e005} \u{e006} \u{e007} \u{e008}\u{e009} abc",
            "#$% &'( )*+ ,-. /:; <=> ?@[ abc",
        ] {
            assert_eq!(page(garbled, 0.0).reading(), Reading::Ocr, "{garbled}");
        }
        for readable in [
            CONTRACT,
            "Breite 12 µm Tiefe 15 µm Höhe 18 µm",
            "Größe über Löwen, naïve Noël où août coûte 5 °C à München für die Bäume",
            "Chương 1 Mở đầu ........................................ 3 Chương 2 ______ 9",
            "Total 1 250 000 | 3 400 000 | 12 500 | 7 800 (100 %)",
            "昨日 図書館 で 本 を 読みました とても 面白かった",
        ] {
            assert_eq!(page(readable, 0.0).reading(), Reading::Layer, "{readable}");
        }
    }

    #[test]
    fn the_layer_is_kept_where_ocr_says_the_same() {
        let misread = CONTRACT.replace("Láng", "Lang");
        assert!(page(CONTRACT, 1.0).layer_beats(&misread));
        assert!(page(CONTRACT, 1.0).layer_beats(""));
        // An earlier program read the scan without Vietnamese.
        let bad = "Hgp dbng thue nha s6 12 dudng Lang, gia 5.000.000 d6ng m6t thang";
        assert!(!page(bad, 1.0).layer_beats(CONTRACT));
        assert!(!page("", 0.0).layer_beats(CONTRACT));
        assert!(!page("Céng hoµ x· héi", 0.0).layer_beats("Cộng hoà xã hội"));
    }

    #[test]
    fn a_page_of_few_words_keeps_them_unless_ocr_finds_more() {
        assert!(page("Chương 1", 0.0).layer_beats("Chuong l"));
        assert!(!page("Trang 3", 0.0).layer_beats(CONTRACT));
        assert!(!page("Trang 3", 0.2).layer_beats("Sơ đồ mạng"));
    }

    #[test]
    fn only_lines_of_the_pictures_are_added() {
        let page = page("Báo cáo doanh thu quý một năm 2026", 0.3);
        let ocr = "Báo cáo doanh thu\nHóa đơn điện lực\n— |\nquý mot năm 2026";
        assert_eq!(page.lines_in_pictures(ocr), "Hóa đơn điện lực");
    }

    #[test]
    fn every_page_gets_its_own_text() {
        assert_eq!(split_layer("a\n\u{c}\u{c}c\u{c}", 3), ["a", "", "c"]);
        assert_eq!(split_layer("", 2), ["", ""]);
    }

    #[test]
    fn pictures_are_measured_against_their_page() {
        let info = "Pages:  3\nPage    1 size:  720 x 720 pts\nPage    1 rot:   0\nPage    2 size:  595 x 842 pts (A4)\n";
        let areas = page_areas(info, 3);
        assert_eq!(areas[0], 100.0);
        assert!((areas[2] - 96.6).abs() < 0.1, "unnamed pages are A4");

        let list = "\
page   num  type   width height color comp bpc  enc interp  object ID x-ppi y-ppi size ratio
--------------------------------------------------------------------------------------------
   1     0 image     500   500  rgb     3   8  jpeg   no         9  0   100   100 98.2K 0.9%
   1     1 smask     500   500  gray    1   8  image  no         9  0   100   100 98.2K 0.9%
   2     2 stencil  1654  2339  -       1   1  ccitt  no   [inline]   200   200 98.0K 0.9%
   9     3 image     500   500  rgb     3   8  jpeg   no         9  0   100   100 98.2K 0.9%
";
        let shares = picture_shares(list, &areas);
        assert_eq!(shares[0], 0.25);
        assert!(shares[1] > 0.99);
        assert_eq!(shares[2], 0.0);
        assert_eq!(picture_shares("", &areas), [0.0; 3]);
    }
}
