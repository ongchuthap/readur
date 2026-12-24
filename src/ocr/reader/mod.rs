//! Reads Vietnamese and what else is written in Latin letters with two small networks, which
//! make far fewer mistakes than Tesseract. Their files are not part of the program:
//! scripts/fetch-models.sh gets them, and without them Tesseract reads everything.

mod finder;
mod letters;
mod networks;
mod order;
mod shapes;
mod shared;

use std::path::Path;

use anyhow::Result;
use image::RgbImage;
use rayon::prelude::*;

use finder::Finder;
use letters::{Letters, Line};

pub use shared::{reader_for, use_models};

const FINDER: &str = "PP-OCRv6_tiny_det.onnx";
const LETTERS: &str = "PP-OCRv5_mobile_rec_vi.onnx";
const SIGNS: &str = "PP-OCRv5_mobile_rec_vi.txt";
const FILES: [&str; 3] = [FINDER, LETTERS, SIGNS];

/// Lines read with less certainty than this are patterns in a picture, not text.
const GUESSED: f32 = 0.5;

/// Whether all the files are there.
fn installed(dir: &Path) -> bool {
    FILES.iter().all(|name| dir.join(name).is_file())
}

pub struct Reader {
    finder: Finder,
    letters: Letters,
    /// Read the lines of all the pictures that are being read, so that one alone is done sooner
    /// and many do not take more cores than they may.
    threads: rayon::ThreadPool,
}

/// What a picture says, and how sure that is, 0 to 100.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Read {
    pub text: String,
    pub confidence: f32,
}

impl Reader {
    /// Reads the files; takes a second. `threads` is how many cores it may keep busy.
    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        Ok(Self {
            threads: rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .thread_name(|number| format!("ocr-lines-{number}"))
                .build()?,
            finder: Finder::load(&dir.join(FINDER))?,
            letters: Letters::load(&dir.join(LETTERS), &dir.join(SIGNS))?,
        })
    }

    pub fn read(&self, picture: &RgbImage) -> Result<Read> {
        let places = self.finder.find(picture)?;
        let lines = places.par_iter();
        let lines: Vec<Line> = self.threads.install(|| {
            lines
                .map(|line| self.letters.read(picture, line))
                .collect::<Result<_>>()
        })?;
        let mut rows = Vec::new();
        let (mut sure, mut letters) = (0.0, 0);
        for row in order::rows(&places) {
            let mut parts = Vec::with_capacity(row.len());
            for line in row {
                let line = &lines[line];
                let long = line.text.chars().count();
                // Also of what is left out: it tells that the page is on its side.
                sure += line.sure * long as f32;
                letters += long;
                if line.sure >= GUESSED && long > 0 {
                    parts.push(line.text.as_str());
                }
            }
            if !parts.is_empty() {
                rows.push(parts.join(" "));
            }
        }
        Ok(Read {
            text: rows.join("\n"),
            confidence: 100.0 * sure / letters.max(1) as f32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the networks: scripts/fetch-models.sh, then cargo test -- --ignored"]
    fn a_receipt_is_read_with_every_mark_and_figure() {
        let models = std::env::var("MODELS_PATH").unwrap_or_else(|_| "./models".to_string());
        let reader = Reader::load(Path::new(&models), 2).unwrap();
        let receipt = image::open("tests/test_images/vietnamese_receipt.png").unwrap();
        let read = reader.read(&receipt.to_rgb8()).unwrap();
        assert_eq!(
            read.text,
            "GIẤY BIÊN NHẬN\n\
             Bà Nguyễn Thị Hường đã nhận đủ tiền thuê nhà tháng 3.\n\
             Tiền thuê 4.500.000\n\
             Tiền điện 851.599\n\
             Tổng cộng 5.351.599"
        );
        assert!(read.confidence > 90.0, "{}", read.confidence);
    }
}
