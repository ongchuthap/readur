//! Reading a picture: with the networks of [`super::reader`] where they know the languages of its
//! owner and are installed, otherwise with Tesseract.

use std::{sync::Arc, time::Instant};

use anyhow::Result;
use tracing::{debug, info, warn};

use super::{
    enhanced::{EnhancedOcrService, OcrResult},
    orientation,
    reader::{reader_for, Reader},
    tesseract_params::{configure_tesseract, mean_confidence, TesseractParams},
};
use crate::{
    models::Settings,
    photos::decode::{picture_at, readable_copy},
    utils::temp_files::TempPath,
};

/// What a picture says, and how sure that is, 0 to 100.
type Words = (String, f32);

/// What reads a picture.
enum Engine {
    Networks(Arc<Reader>),
    /// With every option the owner's settings select: language, engine and segmentation modes,
    /// DPI, character lists.
    Tesseract(TesseractParams),
}

impl Engine {
    async fn read(&self, path: &str) -> Result<Words> {
        let path = path.to_string();
        // Both keep a core busy, so they work on the blocking thread pool
        match self {
            Self::Networks(reader) => {
                let reader = reader.clone();
                tokio::task::spawn_blocking(move || {
                    let read = reader.read(&picture_at(&path)?)?;
                    Ok((read.text, read.confidence))
                })
                .await?
            }
            Self::Tesseract(params) => {
                let params = params.clone();
                tokio::task::spawn_blocking(move || {
                    let mut tesseract = configure_tesseract(&path, &params)?;
                    let text = tesseract.get_text()?.trim().to_string();
                    Ok((text, mean_confidence(&mut tesseract)))
                })
                .await?
            }
        }
    }
}

impl EnhancedOcrService {
    /// Extract text from image with high-quality OCR settings
    pub async fn extract_text_from_image(
        &self,
        file_path: &str,
        settings: &Settings,
    ) -> Result<OcrResult> {
        let started = Instant::now();
        info!("Starting enhanced OCR for image: {}", file_path);

        // What follows knows neither HEIC nor how a camera was held
        let source = self.resolve_file_path(file_path).await?;
        let upright = readable_copy(source, &self.temp_dir, settings.auto_rotate_images).await?;
        let file_path = upright.as_ref().map_or(file_path, TempPath::as_str);

        let result = match self.read_with_networks(file_path, settings).await {
            Some(words) => result(words, vec!["Read by PP-OCR".to_string()], None),
            None => self.read_with_tesseract(file_path, settings).await?,
        };
        let processing_time_ms = started.elapsed().as_millis() as u64;
        debug!(
            "OCR completed: {} words, {:.1}% confidence, {}ms",
            result.word_count, result.confidence, processing_time_ms
        );
        Ok(OcrResult {
            processing_time_ms,
            ..result
        })
    }

    /// `None` leaves the picture to Tesseract. The networks take it as it is: they were trained on
    /// photos and scans, and preprocessing would only take colours and detail away.
    async fn read_with_networks(&self, file_path: &str, settings: &Settings) -> Option<Words> {
        let of = settings.clone();
        let reader = tokio::task::spawn_blocking(move || reader_for(&of));
        let engine = Engine::Networks(reader.await.ok().flatten()?);
        let path = self.resolve_file_path(file_path).await.ok()?;
        let words = self.read_upright(&path, &engine, settings).await;
        words
            .inspect_err(|e| warn!("Tesseract reads {file_path}, as the networks failed: {e:#}"))
            .ok()
    }

    async fn read_with_tesseract(&self, file_path: &str, settings: &Settings) -> Result<OcrResult> {
        // The preprocessed copy is a temp file
        let (processed, steps) = if settings.enable_image_preprocessing {
            let (path, steps) = self.preprocess_image(file_path, settings).await?;
            (Some(TempPath::new(path)), steps)
        } else {
            (None, Vec::new())
        };
        let path = processed.as_ref().map_or(file_path, TempPath::as_str);
        let engine = Engine::Tesseract(TesseractParams::from_settings(settings));
        let words = self.read_upright(path, &engine, settings).await?;
        // It is handed to the caller, who then owns it, only when it is to be saved for review;
        // otherwise its guard removes it here and no path to a deleted file is returned
        let kept = processed
            .filter(|_| settings.save_processed_images)
            .map(TempPath::keep);
        Ok(result(words, steps, kept))
    }

    /// Reads a picture, and once more turned the way its letters stand when they may be on their
    /// side.
    async fn read_upright(
        &self,
        path: &str,
        engine: &Engine,
        settings: &Settings,
    ) -> Result<Words> {
        let (text, confidence) = engine.read(path).await?;
        // Nothing at all is not text on its side: most photos have none
        let nothing = matches!(engine, Engine::Networks(_)) && confidence == 0.0;
        if nothing || !settings.ocr_detect_orientation || confidence >= orientation::UNSURE {
            return Ok((text, confidence));
        }
        let turned = self.read_turned(path, engine).await;
        Ok(turned
            .filter(|(_, turned)| *turned > confidence)
            .unwrap_or((text, confidence)))
    }

    /// What is read from the picture after turning it the way its letters stand, with the
    /// confidence; `None` when it is upright as far as can be told.
    async fn read_turned(&self, path: &str, engine: &Engine) -> Option<Words> {
        let turned = async {
            let Some(copy) = orientation::turned_copy(path, &self.temp_dir).await? else {
                return Ok(None);
            };
            engine.read(copy.as_str()).await.map(Some)
        };
        turned.await.unwrap_or_else(|e: anyhow::Error| {
            debug!("Orientation of {} not corrected: {}", path, e);
            None
        })
    }
}

fn result((text, confidence): Words, steps: Vec<String>, kept: Option<String>) -> OcrResult {
    OcrResult {
        word_count: text.split_whitespace().count(),
        text,
        confidence,
        processing_time_ms: 0,
        preprocessing_applied: steps,
        processed_image_path: kept,
    }
}
