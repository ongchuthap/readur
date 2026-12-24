//! Reading documents page by page with the real tools (poppler-utils and tesseract): what of a
//! PDF is read from its text layer and what by OCR, TIFF files of several pages, and pages lying
//! on their side.

use std::path::Path;

use image::{codecs::tiff::TiffEncoder, DynamicImage, GrayImage, ImageEncoder};

use super::*;
use crate::ocr::tesseract_params::TesseractParams;

/// A4 in points.
const PAGE: (u32, u32) = (595, 842);

/// A picture on a page, `width` by `height` points large.
struct Placed<'a> {
    picture: &'a GrayImage,
    width: u32,
    height: u32,
}

/// A PDF with a line of text and a picture on each page, where given.
fn pdf_of(pages: &[(&str, Option<Placed>)]) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        Vec::new(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    let mut kids = String::new();
    for (text, placed) in pages {
        let page = objects.len() + 1;
        kids += &format!("{page} 0 R ");
        let mut content = format!("BT /F1 12 Tf 60 780 Td ({text}) Tj ET\n");
        let mut pictures = String::new();
        if let Some(placed) = placed {
            let (width, height) = (placed.width, placed.height);
            content += &format!("q {width} 0 0 {height} 0 0 cm /P Do Q\n");
            pictures = format!("/XObject << /P {} 0 R >>", page + 2);
        }
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {} 0 R \
                 /Resources << /Font << /F1 3 0 R >> {pictures} >> >>",
                PAGE.0,
                PAGE.1,
                page + 1
            )
            .into_bytes(),
        );
        objects.push(stream("", content.as_bytes()));
        if let Some(placed) = placed {
            let (width, height) = placed.picture.dimensions();
            let kind = format!(
                "/Type /XObject /Subtype /Image /Width {width} /Height {height} \
                 /ColorSpace /DeviceGray /BitsPerComponent 8"
            );
            objects.push(stream(&kind, placed.picture.as_raw()));
        }
    }
    objects[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes();

    let mut file = b"%PDF-1.4\n".to_vec();
    let mut offsets = String::new();
    for (number, object) in (1..).zip(&objects) {
        offsets += &format!("{:010} 00000 n \n", file.len());
        file.extend(format!("{number} 0 obj\n").bytes());
        file.extend(object);
        file.extend(b"\nendobj\n");
    }
    let (start, size) = (file.len(), objects.len() + 1);
    file.extend(
        format!(
            "xref\n0 {size}\n0000000000 65535 f \n{offsets}\
             trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
        )
        .bytes(),
    );
    file
}

fn stream(kind: &str, data: &[u8]) -> Vec<u8> {
    let mut object = format!("<< {kind} /Length {} >>\nstream\n", data.len()).into_bytes();
    object.extend(data);
    object.extend(b"\nendstream");
    object
}

#[allow(deprecated)]
fn service(temp_dir: &Path) -> EnhancedOcrService {
    let dir = temp_dir.to_string_lossy().into_owned();
    EnhancedOcrService::new(dir.clone(), FileService::new(dir), 100, 100, 300)
}

fn open(path: impl AsRef<Path>) -> DynamicImage {
    image::open(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

/// "Test 1 / This is some text from text 1" in the middle of a white A4 page.
fn scan_of(test_image: &str) -> GrayImage {
    // Over white: the pictures' background is transparent
    let line = open(test_image).to_rgba8();
    let mut page = GrayImage::from_pixel(1240, 1754, image::Luma([255]));
    for (x, y, pixel) in line.enumerate_pixels() {
        let [red, green, blue, alpha] = pixel.0.map(u32::from);
        let grey = (red + green + blue) / 3 * alpha / 255 + 255 - alpha;
        page.put_pixel(300 + x, 600 + y, image::Luma([grey as u8]));
    }
    page
}

async fn read(dir: &Path, name: &str, data: &[u8], mime_type: &str) -> OcrResult {
    let path = dir.join(name);
    std::fs::write(&path, data).unwrap();
    service(dir)
        .extract_text_with_context(
            path.to_str().unwrap(),
            mime_type,
            name,
            data.len() as i64,
            &Settings::default(),
            None,
        )
        .await
        .expect("poppler-utils and tesseract are required for this test")
}

const LINE: &str = "Invoice number 4711 of March 2026 for the rent";

#[tokio::test]
async fn a_logo_on_a_page_of_text_needs_no_ocr() {
    let dir = tempfile::tempdir().unwrap();
    let picture = GrayImage::from_pixel(90, 60, image::Luma([90]));
    let logo = || Placed {
        picture: &picture,
        width: 90,
        height: 60,
    };
    let pages: Vec<_> = (0..120).map(|_| (LINE, Some(logo()))).collect();
    let result = read(dir.path(), "a.pdf", &pdf_of(&pages), "application/pdf").await;
    assert_eq!(
        result.preprocessing_applied,
        ["PDF text extraction (pdftotext)"]
    );
    assert_eq!(result.text.matches(LINE).count(), 120);
}

#[tokio::test]
async fn only_scanned_pages_are_read_by_ocr_and_all_stay_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let picture = scan_of("tests/test_images/test1.png");
    let scan = Placed {
        picture: &picture,
        width: PAGE.0,
        height: PAGE.1,
    };
    let last = "The last page has letters of its own again";
    let pages = pdf_of(&[(LINE, None), ("", Some(scan)), ("", None), (last, None)]);
    let result = read(dir.path(), "a.pdf", &pages, "application/pdf").await;
    assert_eq!(
        result.preprocessing_applied,
        [
            "PDF text extraction (pdftotext)",
            "PDF page-to-image OCR (1 pages)"
        ]
    );
    let texts: Vec<&str> = result.text.split("--- Page Break ---").collect();
    assert_eq!(texts.len(), 3, "{}", result.text);
    assert_eq!(texts[0].trim(), LINE);
    assert!(texts[1].contains("some text from text 1"), "{}", texts[1]);
    assert_eq!(texts[2].trim(), last);
    let sure = result.confidence;
    assert!(sure > 80.0, "{sure}: the blank page does not count");
}

/// The invisible layer an earlier program made of a scan may be worse than what OCR reads now,
/// or the same without mistakes.
#[tokio::test]
async fn a_scan_keeps_its_old_text_only_when_ocr_agrees() {
    let dir = tempfile::tempdir().unwrap();
    let picture = scan_of("tests/test_images/test1.png");
    let layer_of = |text| {
        let scan = Placed {
            picture: &picture,
            width: PAGE.0,
            height: PAGE.1,
        };
        pdf_of(&[(text, Some(scan))])
    };
    let bad = layer_of("Tcst l Thls ls sorne tcxt frorn tcxt l");
    let result = read(dir.path(), "bad.pdf", &bad, "application/pdf").await;
    assert!(
        result.text.contains("some text from text 1"),
        "{}",
        result.text
    );

    let good = layer_of("Test 1 This is some text from text 1");
    let result = read(dir.path(), "good.pdf", &good, "application/pdf").await;
    assert_eq!(result.text, "Test 1 This is some text from text 1");
}

#[tokio::test]
async fn every_page_of_a_tiff_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let pages = ["test1.png", "test2.jpg", "test3.jpeg"].map(|name| {
        let scan = scan_of(&format!("tests/test_images/{name}"));
        let mut file = std::io::Cursor::new(Vec::new());
        TiffEncoder::new(&mut file)
            .write_image(
                &scan,
                scan.width(),
                scan.height(),
                image::ExtendedColorType::L8,
            )
            .unwrap();
        file.into_inner()
    });
    let tiff = super::super::tiff_pages::tests::joined(&pages);
    let result = read(dir.path(), "fax.tiff", &tiff, "image/tiff").await;
    let at = |n: u8| {
        let line = format!("some text from text {n}");
        let found = result.text.find(&line);
        found.unwrap_or_else(|| panic!("no page {n} in {}", result.text))
    };
    assert!(at(1) < at(2) && at(2) < at(3), "{}", result.text);
}

#[tokio::test]
async fn a_page_on_its_side_or_head_is_read_upright() {
    let dir = tempfile::tempdir().unwrap();
    let ocr = service(dir.path());
    let book = Path::new(env!("CARGO_MANIFEST_DIR")).join("test_files/porters-handbook_en.pdf");
    // Coarse, to be quick
    let settings = Settings {
        ocr_dpi: 150,
        ..Settings::default()
    };
    let params = TesseractParams::from_settings(&settings);
    let rendered = ocr
        .render_pdf_pages(book.to_str().unwrap(), 20, 20, &params)
        .await
        .unwrap();
    let page = open(&rendered[0]);
    let page = page.crop_imm(0, 0, page.width(), page.height() / 2);
    page.save(dir.path().join("upright.png")).unwrap();
    let upright = ocr
        .extract_text_from_image(dir.path().join("upright.png").to_str().unwrap(), &settings)
        .await
        .unwrap();
    let words: std::collections::HashSet<&str> = upright.text.split_whitespace().collect();
    for (turn, turned) in [
        ("right", page.rotate90()),
        ("around", page.rotate180()),
        ("left", page.rotate270()),
    ] {
        let path = dir.path().join(format!("{turn}.png"));
        turned.save(&path).unwrap();
        let read = ocr
            .extract_text_from_image(path.to_str().unwrap(), &settings)
            .await
            .unwrap();
        let known = words
            .iter()
            .filter(|word| read.text.contains(**word))
            .count();
        assert!(
            known * 10 > words.len() * 9,
            "turned {turn}: {known} of {} words in {}",
            words.len(),
            read.text
        );
    }
}

/// Bytes counted as characters used to cut this text inside a letter.
#[tokio::test]
async fn the_words_of_a_long_vietnamese_text_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let text = "a điện nước ".repeat(80_000);
    assert!(text.len() > 1_000_000);
    assert_eq!(service(dir.path()).count_words_safely(&text), 240_000);
}
