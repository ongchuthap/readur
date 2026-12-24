//! Reading PDFs: every page's own text where it has some, OCR where it has not.

use std::time::Instant;

use anyhow::{anyhow, Result};
use tokio::process::Command;
use tracing::{debug, info, warn};

use super::{
    enhanced::{
        is_valid_pdf, ocrmypdf_ocr_command_args, ocrmypdf_strategy1_args, ocrmypdf_strategy2_args,
        EnhancedOcrService, OcrResult, ProgressCallback,
    },
    pdf_pages::{page_areas, picture_shares, split_layer, PdfPage, Reading, PAGE_BREAK},
    tesseract_params::{ocrmypdf_strategy_with_params, write_tesseract_config, TesseractParams},
    user_settings::ocr_time_limit,
};
use crate::{
    models::Settings,
    utils::{
        pdftoppm::list_page_images,
        temp_files::{TempPageImages, TempPath},
    },
};

/// The confidence of text that is in the file, as opposed to read from a picture.
const LAYER_CONFIDENCE: f32 = 95.0;

/// The text of one page, how sure it is, and whether OCR read any of it.
struct PageText {
    text: String,
    confidence: f32,
    by_ocr: bool,
}

impl PageText {
    fn of_layer(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            confidence: LAYER_CONFIDENCE,
            by_ocr: false,
        }
    }
}

impl EnhancedOcrService {
    /// Extract text from a PDF: from the text layer of the pages that have a readable one, by OCR
    /// from the others.
    pub async fn extract_text_from_pdf(
        &self,
        file_path: &str,
        settings: &Settings,
        progress_callback: Option<ProgressCallback>,
    ) -> Result<OcrResult> {
        let started = Instant::now();
        info!("Extracting text from PDF: {}", file_path);
        self.check_pdf(file_path).await?;

        match self.pdf_pages(file_path).await {
            Ok(pages) if pages.iter().all(|page| page.reading() == Reading::Layer) => {
                let texts = pages.into_iter().map(|page| PageText::of_layer(page.text));
                return self.pdf_result(texts.collect(), started);
            }
            Ok(pages) if self.is_pdftoppm_available().await => {
                let read = self
                    .read_pdf_pages(file_path, &pages, settings, started, progress_callback)
                    .await;
                match read {
                    Ok(result) if result.word_count > 0 => return Ok(result),
                    Ok(_) => warn!("OCR of the pages of '{}' found no words", file_path),
                    Err(e) => warn!("OCR of the pages of '{}' failed: {}", file_path, e),
                }
            }
            Ok(_) => {}
            Err(e) => warn!("The pages of '{}' could not be told: {}", file_path, e),
        }
        self.extract_text_from_pdf_with_ocr(file_path, settings, started)
            .await
    }

    /// Refuses a file that is too large or not a PDF.
    async fn check_pdf(&self, file_path: &str) -> Result<()> {
        use tokio::io::AsyncReadExt;

        let file_size = tokio::fs::metadata(file_path).await?.len();
        if file_size > self.max_pdf_size {
            return Err(anyhow!(
                "PDF file too large: {:.1} MB (max: {:.1} MB). Consider splitting the PDF.",
                file_size as f64 / (1024.0 * 1024.0),
                self.max_pdf_size as f64 / (1024.0 * 1024.0)
            ));
        }
        let mut header = vec![0u8; 1024.min(file_size as usize)];
        let mut file = tokio::fs::File::open(file_path).await?;
        file.read_exact(&mut header).await?;
        if !is_valid_pdf(&header) {
            let printable = |b: &u8| match b {
                32..=126 => *b as char,
                _ => '.',
            };
            return Err(anyhow!(
                "Invalid PDF file: Missing or corrupted PDF header. File size: {} bytes, Header: {:?}",
                file_size,
                header.iter().take(50).map(printable).collect::<String>()
            ));
        }
        Ok(())
    }

    /// What each page of a PDF holds. A tool that fails leaves its part empty: a page without a
    /// known text layer is read by OCR.
    pub async fn pdf_pages(&self, file_path: &str) -> Result<Vec<PdfPage>> {
        let count = self.get_pdf_page_count(file_path).await?;
        let layer = ["-layout", file_path, "-"];
        let sizes = ["-f", "1", "-l", "-1", file_path];
        let pictures = ["-list", file_path];
        let (layer, sizes, pictures) = tokio::join!(
            printed_by("pdftotext", &layer),
            printed_by("pdfinfo", &sizes),
            printed_by("pdfimages", &pictures),
        );
        let layer = split_layer(&layer.unwrap_or_default(), count);
        let areas = page_areas(&sizes.unwrap_or_default(), count);
        let shares = picture_shares(&pictures.unwrap_or_default(), &areas);
        let page = |(text, picture_share)| PdfPage {
            text,
            picture_share,
        };
        Ok(layer.into_iter().zip(shares).map(page).collect())
    }

    /// The pages' texts as one. Blank pages count for nothing: there was nothing to be sure of.
    fn pdf_result(&self, mut pages: Vec<PageText>, started: Instant) -> Result<OcrResult> {
        if pages.is_empty() {
            return Err(anyhow!("Failed to OCR any pages from PDF"));
        }
        pages.retain(|page| !page.text.trim().is_empty());
        let sum: f32 = pages.iter().map(|page| page.confidence).sum();
        let confidence = sum / pages.len().max(1) as f32;
        let by_ocr = pages.iter().filter(|page| page.by_ocr).count();
        let mut steps = Vec::new();
        if by_ocr < pages.len() {
            steps.push("PDF text extraction (pdftotext)".to_string());
        }
        if by_ocr > 0 {
            steps.push(format!("PDF page-to-image OCR ({by_ocr} pages)"));
        }
        let page_break = if by_ocr > 0 { PAGE_BREAK } else { "\n\u{c}" };
        let texts: Vec<&str> = pages.iter().map(|page| page.text.trim_end()).collect();
        let text = texts.join(page_break).trim().to_string();
        let word_count = self.count_words_safely(&text);
        info!(
            "PDF read: {} pages with text, {} of them by OCR, {} words, {:.1}% avg confidence",
            pages.len(),
            by_ocr,
            word_count,
            confidence
        );
        Ok(OcrResult {
            text,
            confidence,
            processing_time_ms: started.elapsed().as_millis() as u64,
            word_count,
            preprocessing_applied: steps,
            processed_image_path: None,
        })
    }

    /// Reads every page in the way its content calls for, in page order.
    pub(crate) async fn read_pdf_pages(
        &self,
        file_path: &str,
        pages: &[PdfPage],
        settings: &Settings,
        started: Instant,
        progress_callback: Option<ProgressCallback>,
    ) -> Result<OcrResult> {
        // A page's preprocessed image is never saved for review, so each page's extraction
        // removes its own
        let settings = &Settings {
            save_processed_images: false,
            ..settings.clone()
        };
        let report = |page: usize| {
            if let Some(callback) = &progress_callback {
                callback(page as i32, pages.len() as i32);
            }
        };
        report(0);
        let mut read = Vec::with_capacity(pages.len());
        for (number, page) in (1..).zip(pages) {
            report(number);
            read.extend(match page.reading() {
                Reading::Layer => Some(PageText::of_layer(page.text.as_str())),
                _ => self.ocr_pdf_page(file_path, number, page, settings).await,
            });
        }
        self.pdf_result(read, started)
    }

    /// Reads one page as a picture and settles what of that and of its text layer to keep. `None`
    /// when neither gives anything because the page could not be read.
    async fn ocr_pdf_page(
        &self,
        file_path: &str,
        number: usize,
        page: &PdfPage,
        settings: &Settings,
    ) -> Option<PageText> {
        let read = async {
            let params = TesseractParams::from_settings(settings);
            let image = self
                .render_pdf_pages(file_path, number, number, &params)
                .await?;
            self.extract_text_from_image(&image[0], settings).await
        };
        let ocr = match read.await {
            Ok(ocr) => ocr,
            Err(e) => {
                warn!("Failed to OCR page {} of '{}': {}", number, file_path, e);
                let layer = PageText::of_layer(page.text.as_str());
                return (!layer.text.is_empty()).then_some(layer);
            }
        };
        if page.reading() == Reading::LayerAndPictures {
            let pictures = page.lines_in_pictures(&ocr.text);
            return Some(PageText {
                by_ocr: !pictures.is_empty(),
                ..PageText::of_layer(format!("{}\n{}", page.text, pictures))
            });
        }
        if page.layer_beats(&ocr.text) {
            return Some(PageText::of_layer(page.text.as_str()));
        }
        Some(PageText {
            text: ocr.text,
            confidence: ocr.confidence,
            by_ocr: true,
        })
    }

    /// Renders the pages `first` to `last` of a PDF as PNG images with pdftoppm, at the owner's
    /// OCR DPI.
    pub(crate) async fn render_pdf_pages(
        &self,
        file_path: &str,
        first: usize,
        last: usize,
        params: &TesseractParams,
    ) -> Result<TempPageImages> {
        // A directory of this render's own: its guard removes every page pdftoppm writes, even if
        // this future is dropped mid-render, without scanning the shared temp dir
        let mut pages = TempPageImages::create(&self.temp_dir, "pdf_pages").await?;
        let prefix = pages.prefix().to_string_lossy().into_owned();
        let output = Command::new("pdftoppm")
            .args(params.pdftoppm_args())
            .args(["-f", &first.to_string(), "-l", &last.to_string()])
            .args([file_path, &prefix])
            .kill_on_drop(true)
            .output()
            .await?;
        if !output.status.success() {
            return Err(anyhow!(
                "pdftoppm failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let images: Vec<String> = list_page_images(&prefix, "png")
            .await?
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        if images.is_empty() {
            return Err(anyhow!("pdftoppm did not produce any image files"));
        }
        pages.set_paths(images);
        Ok(pages)
    }

    /// Extract text from a PDF with ocrmypdf, for one whose pages cannot be read one by one.
    pub(crate) async fn extract_text_from_pdf_with_ocr(
        &self,
        file_path: &str,
        settings: &Settings,
        started: Instant,
    ) -> Result<OcrResult> {
        info!("Starting OCR extraction for PDF: {}", file_path);
        if !runs("ocrmypdf", "--version").await {
            return Err(anyhow!(
                "ocrmypdf is not available on this system. To extract text from image-based PDFs like '{}', please install ocrmypdf. \
                On Ubuntu/Debian: 'apt-get install ocrmypdf'. \
                On macOS: 'brew install ocrmypdf'. \
                Alternatively, convert the PDF to images and upload those instead.",
                file_path
            ));
        }

        // Temporary output PDF and sidecar text for this run
        let temp_ocr = TempPath::unique(&self.temp_dir, "ocr", "pdf");
        let sidecar = TempPath::new(format!("{}.txt", temp_ocr.as_str()));
        // The owner's language, engine and segmentation modes and character lists replace the
        // strategies' defaults
        let params = TesseractParams::from_settings(settings);
        let config_file = write_tesseract_config(&params, &self.temp_dir)
            .await?
            .map(TempPath::new);
        let config_file = config_file.as_ref().map(TempPath::as_str);
        let pages = self.get_pdf_page_count(file_path).await.unwrap_or(1);
        let limit = ocr_time_limit(settings, pages);

        // A timeout drops the run, and kill_on_drop stops the ocrmypdf process with it.
        let run = async {
            let strategies = [
                ("standard", ocrmypdf_strategy1_args()),
                ("recovery", ocrmypdf_strategy2_args()),
            ];
            let mut last = None;
            for (name, strategy) in strategies {
                let output = Command::new("ocrmypdf")
                    .args(ocrmypdf_ocr_command_args(
                        &ocrmypdf_strategy_with_params(&strategy, &params, config_file),
                        sidecar.as_str(),
                        file_path,
                        temp_ocr.as_str(),
                    ))
                    .kill_on_drop(true)
                    .output()
                    .await?;
                if output.status.success() {
                    return Ok::<_, anyhow::Error>(output);
                }
                warn!("ocrmypdf {} strategy failed for '{}'", name, file_path);
                last = Some(output);
            }
            Ok(last.expect("at least one strategy ran"))
        };
        let output = tokio::time::timeout(limit, run).await.map_err(|_| {
            anyhow!(
                "ocrmypdf timed out after {:?} for file '{}'",
                limit,
                file_path
            )
        })??;
        if !output.status.success() {
            return Err(anyhow!(
                "OCR failed for '{}' after trying multiple strategies.\n\
                \n\
                Exit code: {}\n\
                Error output:\n{}\n{}\n\
                \n\
                Possible causes and solutions:\n\
                1. PDF contains very large images (high DPI scans) - try reducing image resolution before upload\n\
                2. Insufficient memory - increase container memory limits (recommended: 2GB+ for large PDFs)\n\
                3. Corrupted or malformed PDF - try re-scanning or re-creating the PDF\n\
                4. Unsupported PDF features - ensure the PDF is not password-protected\n\
                \n\
                For large documents, consider splitting into smaller files before uploading.",
                file_path,
                output.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&output.stderr),
                String::from_utf8_lossy(&output.stdout)
            ));
        }

        // The text ocrmypdf wrote to the sidecar during the OCR run
        let written = tokio::fs::read_to_string(sidecar.as_str())
            .await
            .map_err(|e| {
                anyhow!(
                    "Failed to read ocrmypdf sidecar text for '{}': {}",
                    file_path,
                    e
                )
            })?;
        let text = text_of_sidecar(&written);
        let word_count = self.count_words_safely(&text);
        info!(
            "OCR extraction completed for '{}': {} words",
            file_path, word_count
        );
        Ok(OcrResult {
            text,
            confidence: 85.0, // OCR is generally lower confidence than direct text extraction
            processing_time_ms: started.elapsed().as_millis() as u64,
            word_count,
            preprocessing_applied: vec!["OCR via ocrmypdf".to_string()],
            processed_image_path: None,
        })
    }

    /// Check if pdftoppm (from poppler-utils) is available on the system
    pub async fn is_pdftoppm_available(&self) -> bool {
        runs("pdftoppm", "-v").await
    }

    /// Get the number of pages in a PDF using pdfinfo
    pub async fn get_pdf_page_count(&self, file_path: &str) -> Result<usize> {
        printed_by("pdfinfo", &[file_path])
            .await?
            .lines()
            .find_map(|line| line.strip_prefix("Pages:"))
            .ok_or_else(|| anyhow!("Could not find page count in pdfinfo output"))?
            .trim()
            .parse()
            .map_err(|e| anyhow!("Failed to parse page count: {}", e))
    }
}

/// What an ocrmypdf sidecar holds of the document: its pages without the notes ocrmypdf leaves in
/// place of those it gave up on, such as one that took Tesseract too long.
fn text_of_sidecar(sidecar: &str) -> String {
    let is_note = |page: &str| {
        page == "[skipped page]"
            || page.starts_with("[OCR skipped on page(s)") && page.ends_with(']')
    };
    let pages = sidecar.split('\u{c}').map(str::trim);
    let pages: Vec<&str> = pages
        .filter(|page| !page.is_empty() && !is_note(page))
        .collect();
    pages.join("\n\u{c}")
}

/// Whether `program` is installed.
async fn runs(program: &str, version_flag: &str) -> bool {
    let output = Command::new(program).arg(version_flag).output().await;
    output.is_ok_and(|output| output.status.success())
}

/// What `program` prints, killed when the future is dropped.
async fn printed_by(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .kill_on_drop(true)
        .output()
        .await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        debug!("{program} failed: {stderr}");
        return Err(anyhow!("{} failed: {}", program, stderr));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::text_of_sidecar;

    #[test]
    fn notes_about_skipped_pages_are_not_text() {
        assert_eq!(text_of_sidecar("[skipped page]"), "");
        assert_eq!(text_of_sidecar("[OCR skipped on page(s) 1-3]\n"), "");
        assert_eq!(
            text_of_sidecar("Trang một\n\u{c}[skipped page]\u{c}Trang ba [skipped page]\n"),
            "Trang một\n\u{c}Trang ba [skipped page]"
        );
    }
}
