use anyhow::{anyhow, Result};
use tracing::{debug, info, warn};
use std::panic::{catch_unwind, AssertUnwindSafe};

#[cfg(feature = "ocr")]
use image::{DynamicImage, ImageBuffer, Luma, GenericImageView};
#[cfg(feature = "ocr")]
use imageproc::{
    contrast::adaptive_threshold,
    morphology::{close, open},
    filter::{median_filter, gaussian_blur_f32},
    distance_transform::Norm,
};
use super::text_formats;
#[cfg(feature = "ocr")]
use super::tesseract_params::{configure_tesseract, mean_confidence};
#[cfg(feature = "ocr")]
use super::{orientation, pdf_pages::PAGE_BREAK, tesseract_params::TesseractParams, tiff_pages};
use super::user_settings::{ocr_time_limit, with_ocr_timeout};

use std::sync::Arc;
use crate::models::Settings;
#[cfg(feature = "ocr")]
use crate::photos::decode::readable_copy;
use crate::services::file_service::FileService;
use super::xml_extractor::XmlOfficeExtractor;
use crate::utils::temp_files::TempPath;

/// Callback for reporting OCR progress (current_page, total_pages).
/// Called synchronously; implementations should use tokio::spawn for async work.
pub type ProgressCallback = Arc<dyn Fn(i32, i32) + Send + Sync>;
// Removed text_sanitization import - now using minimal inline sanitization

/// Arguments for ocrmypdf Strategy 1: Standard OCR with cleaning.
/// These must only use flags supported by ocrmypdf >= 14.0.
pub fn ocrmypdf_strategy1_args() -> Vec<&'static str> {
    vec![
        "--force-ocr",
        "-O2",
        "--deskew",
        "--clean",
        "--language", "eng",
    ]
}

/// Arguments for ocrmypdf Strategy 2: Recovery mode with reduced optimization.
/// These must only use flags supported by ocrmypdf >= 14.0.
pub fn ocrmypdf_strategy2_args() -> Vec<&'static str> {
    vec![
        "--force-ocr",
        "--remove-background",
        "-O1",
        "--language", "eng",
    ]
}

/// Full ocrmypdf command line for one OCR strategy: the strategy flags, then
/// `--sidecar <sidecar_path>` so the recognised text is written as the pages are
/// OCR'd, then the input and output PDFs.
///
/// The text must come from this run's sidecar. Re-reading the OCR'd PDF with a
/// second `ocrmypdf --skip-text --sidecar` pass skips every page (they now carry
/// a text layer) and the sidecar holds only "[OCR skipped on page(s) N]".
pub fn ocrmypdf_ocr_command_args<S: AsRef<str>>(
    strategy_args: &[S],
    sidecar_path: &str,
    input_path: &str,
    output_path: &str,
) -> Vec<String> {
    let mut args: Vec<String> = strategy_args.iter().map(|a| a.as_ref().to_string()).collect();
    args.push("--sidecar".to_string());
    args.push(sidecar_path.to_string());
    args.push(input_path.to_string());
    args.push(output_path.to_string());
    args
}

#[derive(Debug, Clone)]
pub struct ImageQualityStats {
    pub average_brightness: f32,
    pub contrast_ratio: f32,
    pub noise_level: f32,
    pub sharpness: f32,
}

#[derive(Debug, Clone)]
pub struct OcrResult {
    pub text: String,
    pub confidence: f32,
    pub processing_time_ms: u64,
    pub word_count: usize,
    pub preprocessing_applied: Vec<String>,
    pub processed_image_path: Option<String>,
}

pub struct EnhancedOcrService {
    pub temp_dir: String,
    pub file_service: FileService,
    pub max_pdf_size: u64,
    pub max_office_document_size: u64,
    pub ocr_timeout_seconds: u64,
}

/// A file the extractors can read; a downloaded one is removed when dropped.
enum LocalFile {
    Stored(String),
    Downloaded(TempPath),
}

impl LocalFile {
    fn path(&self) -> &str {
        match self {
            Self::Stored(path) => path,
            Self::Downloaded(copy) => copy.as_str(),
        }
    }
}

/// Reads the text of an image, and Tesseract's confidence in it, with every Tesseract option the
/// owner's settings select (language, engine and segmentation modes, DPI, character lists).
#[cfg(feature = "ocr")]
async fn read_image(image_path: &str, settings: &Settings) -> Result<(String, f32)> {
    let params = TesseractParams::from_settings(settings);
    let image_path = image_path.to_string();
    // CPU-intensive, so on the blocking thread pool
    tokio::task::spawn_blocking(move || {
        let mut tesseract = configure_tesseract(&image_path, &params)?;
        let text = tesseract.get_text()?.trim().to_string();
        Ok((text, mean_confidence(&mut tesseract)))
    })
    .await?
}

impl EnhancedOcrService {
    pub fn new(temp_dir: String, file_service: FileService, max_pdf_size_mb: u64, max_office_document_size_mb: u64, ocr_timeout_seconds: u64) -> Self {
        // Every extractor writes its scratch files here (TEMP_DIR may name a
        // directory that does not exist yet); a failure surfaces on first write.
        let _ = std::fs::create_dir_all(&temp_dir);
        Self {
            temp_dir,
            file_service,
            max_pdf_size: max_pdf_size_mb * 1024 * 1024,
            max_office_document_size: max_office_document_size_mb * 1024 * 1024,
            ocr_timeout_seconds,
        }
    }
    

    /// Extract text from image with high-quality OCR settings
    #[cfg(feature = "ocr")]
    pub async fn extract_text_from_image(&self, file_path: &str, settings: &Settings) -> Result<OcrResult> {
        let start_time = std::time::Instant::now();
        info!("Starting enhanced OCR for image: {}", file_path);

        // Tesseract and the steps below know neither HEIC nor how a camera was held
        let source = self.resolve_file_path(file_path).await?;
        let upright = readable_copy(source, &self.temp_dir, settings.auto_rotate_images).await?;
        let file_path = upright.as_ref().map_or(file_path, TempPath::as_str);

        // Load and preprocess the image; the preprocessed copy is a temp file
        let (processed_image, preprocessing_applied) = if settings.enable_image_preprocessing {
            let (processed_path, steps) = self.preprocess_image(file_path, settings).await?;
            (Some(TempPath::new(processed_path)), steps)
        } else {
            (None, Vec::new())
        };
        let processed_image_path = processed_image.as_ref().map_or(file_path, TempPath::as_str).to_string();
        
        let (text, confidence) = read_image(&processed_image_path, settings).await?;
        let (text, confidence) = if settings.ocr_detect_orientation && confidence < orientation::UNSURE {
            self.read_turned(&processed_image_path, settings).await
                .filter(|(_, turned)| *turned > confidence)
                .unwrap_or((text, confidence))
        } else {
            (text, confidence)
        };

        let processing_time = start_time.elapsed().as_millis() as u64;
        let word_count = text.split_whitespace().count();
        
        debug!(
            "OCR completed: {} words, {:.1}% confidence, {}ms",
            word_count, confidence, processing_time
        );
        
        // The preprocessed image is handed to the caller, who then owns it,
        // only when it is to be saved for review; otherwise its guard removes
        // it here and no path to a deleted file is returned
        let result_processed_image_path = processed_image
            .filter(|_| settings.save_processed_images)
            .map(TempPath::keep);
        
        Ok(OcrResult {
            text,
            confidence,
            processing_time_ms: processing_time,
            word_count,
            preprocessing_applied,
            processed_image_path: result_processed_image_path,
        })
    }

    /// What is read from the picture after turning it the way its letters stand, with the
    /// confidence; `None` when it is upright as far as can be told.
    #[cfg(feature = "ocr")]
    async fn read_turned(&self, image_path: &str, settings: &Settings) -> Option<(String, f32)> {
        let turned = async {
            let Some(copy) = orientation::turned_copy(image_path, &self.temp_dir).await? else {
                return Ok(None);
            };
            read_image(copy.as_str(), settings).await.map(Some)
        };
        turned.await.unwrap_or_else(|e: anyhow::Error| {
            debug!("Orientation of {} not corrected: {}", image_path, e);
            None
        })
    }

    /// Extract the text of every page of a TIFF file.
    #[cfg(feature = "ocr")]
    async fn extract_text_from_tiff(&self, file_path: &str, settings: &Settings, progress_callback: Option<ProgressCallback>) -> Result<OcrResult> {
        let mut data = tokio::fs::read(file_path).await?;
        let pages = tiff_pages::page_offsets(&data);
        if pages.len() < 2 {
            return self.extract_text_from_image(file_path, settings).await;
        }
        // One preprocessed image cannot stand for all the pages, so none is kept for review
        let settings = &Settings { save_processed_images: false, ..settings.clone() };
        let copy = TempPath::unique(&self.temp_dir, "tiff_page", "tiff");
        let mut read = Vec::new();
        for (number, offset) in (1..).zip(&pages) {
            if let Some(ref callback) = progress_callback {
                callback(number, pages.len() as i32);
            }
            tiff_pages::show_page(&mut data, *offset);
            tokio::fs::write(copy.as_str(), &data).await?;
            match self.extract_text_from_image(copy.as_str(), settings).await {
                Ok(page) => read.push(page),
                Err(e) => warn!("Failed to OCR page {} of {}: {}", number, file_path, e),
            }
        }
        if read.is_empty() {
            return Err(anyhow!("Failed to OCR any pages of the TIFF file"));
        }
        let processing_time_ms = read.iter().map(|page| page.processing_time_ms).sum();
        // Blank pages count for nothing: there was nothing to be sure of
        read.retain(|page| !page.text.is_empty());
        let texts: Vec<&str> = read.iter().map(|page| page.text.as_str()).collect();
        Ok(OcrResult {
            text: texts.join(PAGE_BREAK),
            confidence: read.iter().map(|page| page.confidence).sum::<f32>() / read.len().max(1) as f32,
            processing_time_ms,
            word_count: read.iter().map(|page| page.word_count).sum(),
            preprocessing_applied: vec![format!("TIFF pages by OCR ({})", read.len())],
            processed_image_path: None,
        })
    }

    /// Preprocess image for optimal OCR quality, especially for challenging conditions
    #[cfg(feature = "ocr")]
    async fn preprocess_image(&self, input_path: &str, settings: &Settings) -> Result<(String, Vec<String>)> {
        // Resolve the file path first
        let resolved_path = self.resolve_file_path(input_path).await?;
        let img = image::open(&resolved_path)?;
        let mut processed_img = img;
        let mut preprocessing_applied = Vec::new();
        
        info!("Original image dimensions: {}x{}", processed_img.width(), processed_img.height());
        
        // Aggressively upscale low-resolution images for better OCR
        processed_img = self.smart_resize_for_ocr(processed_img, settings)?;
        
        // Convert to grayscale for better OCR
        let gray_img = processed_img.to_luma8();
        let mut processed_gray = gray_img;
        
        // Analyze image quality and apply appropriate enhancements
        let quality_stats = self.analyze_image_quality(&processed_gray);
        info!("Image quality analysis: brightness={:.1}, contrast={:.1}, noise_level={:.1}, sharpness={:.1}", 
               quality_stats.average_brightness, quality_stats.contrast_ratio, quality_stats.noise_level, quality_stats.sharpness);
        
        // Determine if image needs enhancement based on quality thresholds
        let needs_enhancement = self.needs_enhancement(&quality_stats, settings);
        
        if !needs_enhancement {
            info!("Image quality is good, skipping enhancement steps");
        } else {
            info!("Image quality needs improvement, applying selective enhancements");
            
            // Apply brightness correction only for very dim images
            if quality_stats.average_brightness < 50.0 || settings.ocr_brightness_boost > 0.0 {
                processed_gray = self.enhance_brightness_and_contrast(processed_gray, &quality_stats, settings)?;
                preprocessing_applied.push("Brightness/contrast correction".to_string());
            }
            
            // Apply noise removal only for very noisy images
            if quality_stats.noise_level > 0.25 || (settings.ocr_remove_noise && settings.ocr_noise_reduction_level > 1) {
                processed_gray = self.adaptive_noise_removal(processed_gray, &quality_stats, settings)?;
                preprocessing_applied.push("Noise reduction".to_string());
            }
            
            // Apply contrast enhancement only for very low contrast images
            if quality_stats.contrast_ratio < 0.2 || (settings.ocr_enhance_contrast && settings.ocr_adaptive_threshold_window_size > 0) {
                let original_gray = processed_gray.clone();
                match self.adaptive_contrast_enhancement(processed_gray, &quality_stats, settings) {
                    Ok(enhanced) => {
                        processed_gray = enhanced;
                        preprocessing_applied.push("Contrast enhancement".to_string());
                    }
                    Err(e) => {
                        warn!("Contrast enhancement failed, using alternative method: {}", e);
                        // Fallback to basic contrast enhancement
                        processed_gray = self.apply_alternative_contrast_enhancement(original_gray.clone(), &quality_stats, settings)
                            .unwrap_or_else(|_| {
                                warn!("Alternative contrast enhancement also failed, using original image");
                                original_gray
                            });
                        preprocessing_applied.push("Basic contrast enhancement".to_string());
                    }
                }
            }
            
            // Apply sharpening only for very blurry images
            if quality_stats.sharpness < 0.2 || settings.ocr_sharpening_strength > 0.5 {
                processed_gray = self.sharpen_image(processed_gray, settings)?;
                preprocessing_applied.push("Image sharpening".to_string());
            }
            
            // Apply morphological operations only if explicitly enabled and image needs it
            if settings.ocr_morphological_operations && quality_stats.noise_level > 0.15 {
                processed_gray = self.apply_morphological_operations(processed_gray)?;
                preprocessing_applied.push("Morphological operations".to_string());
            }
        }
        
        // Save processed image to temporary file
        let temp_path = TempPath::unique(&self.temp_dir, "processed", "png");
        let dynamic_processed = DynamicImage::ImageLuma8(processed_gray);
        dynamic_processed.save(temp_path.as_str())?;
        let temp_path = temp_path.keep();
        
        info!("Processed image saved to: {}", temp_path);
        Ok((temp_path, preprocessing_applied))
    }

    /// Determine if image needs enhancement based on quality thresholds
    #[cfg(feature = "ocr")]
    fn needs_enhancement(&self, stats: &ImageQualityStats, settings: &Settings) -> bool {
        // If user wants to skip enhancement entirely, respect that
        if settings.ocr_skip_enhancement {
            info!("OCR enhancement disabled by user setting");
            return false;
        }
        
        // Use user-configurable thresholds
        let brightness_threshold = settings.ocr_quality_threshold_brightness;
        let contrast_threshold = settings.ocr_quality_threshold_contrast;
        let noise_threshold = settings.ocr_quality_threshold_noise;
        let sharpness_threshold = settings.ocr_quality_threshold_sharpness;
        
        // Check if any metric falls below acceptable quality thresholds
        let needs_brightness_fix = stats.average_brightness < brightness_threshold;
        let needs_contrast_fix = stats.contrast_ratio < contrast_threshold;
        let needs_noise_fix = stats.noise_level > noise_threshold;
        let needs_sharpening = stats.sharpness < sharpness_threshold;
        
        // Also check if user has explicitly enabled aggressive enhancement
        let user_wants_enhancement = settings.ocr_brightness_boost > 0.0 ||
                                    settings.ocr_contrast_multiplier > 1.0 ||
                                    settings.ocr_noise_reduction_level > 1 ||
                                    settings.ocr_sharpening_strength > 0.0;
        
        let needs_enhancement = needs_brightness_fix || needs_contrast_fix || needs_noise_fix || needs_sharpening || user_wants_enhancement;
        
        info!("Enhancement decision: brightness_ok={}, contrast_ok={}, noise_ok={}, sharpness_ok={}, user_enhancement={}, needs_enhancement={}", 
              !needs_brightness_fix, !needs_contrast_fix, !needs_noise_fix, !needs_sharpening, user_wants_enhancement, needs_enhancement);
        
        needs_enhancement
    }
    
    /// Resize for OCR: small images up, large ones down, within the owner's
    /// maximum image size and upscale factor (see `preprocess_dimensions`).
    #[cfg(feature = "ocr")]
    fn smart_resize_for_ocr(&self, img: DynamicImage, settings: &Settings) -> Result<DynamicImage> {
        let (width, height) = img.dimensions();
        let (new_width, new_height) =
            super::tesseract_params::preprocess_dimensions(width, height, settings);
        if (new_width, new_height) == (width, height) {
            return Ok(img);
        }
        info!("Resizing image {}x{} to {}x{} for OCR", width, height, new_width, new_height);
        // Lanczos3 for the best quality when scaling up
        Ok(img.resize_exact(new_width, new_height, image::imageops::FilterType::Lanczos3))
    }

    /// Analyze image quality metrics
    #[cfg(feature = "ocr")]
    fn analyze_image_quality(&self, img: &ImageBuffer<Luma<u8>, Vec<u8>>) -> ImageQualityStats {
        let (width, height) = img.dimensions();
        let pixel_count = (width as u64) * (height as u64);
        
        // For very large images, use sampling to avoid performance issues and overflow
        let (average_brightness, variance) = if pixel_count > 4_000_000 { // > 4 megapixels
            self.analyze_quality_sampled(img)
        } else {
            self.analyze_quality_full(img)
        };
        
        let contrast_ratio = variance.sqrt() / 255.0;
        
        // Estimate noise level using local variance
        let noise_level = self.estimate_noise_level(img);
        
        // Estimate sharpness using gradient magnitude
        let sharpness = self.estimate_sharpness(img);
        
        ImageQualityStats {
            average_brightness,
            contrast_ratio,
            noise_level,
            sharpness,
        }
    }
    
    /// Analyze quality for normal-sized images (< 4 megapixels)
    #[cfg(feature = "ocr")]
    fn analyze_quality_full(&self, img: &ImageBuffer<Luma<u8>, Vec<u8>>) -> (f32, f32) {
        let pixels: Vec<u8> = img.pixels().map(|p| p[0]).collect();
        let pixel_count = pixels.len() as f32;
        
        // Calculate average brightness using u64 to prevent overflow
        let sum: u64 = pixels.iter().map(|&p| p as u64).sum();
        let average_brightness = sum as f32 / pixel_count;
        
        // Calculate variance
        let variance: f32 = pixels.iter()
            .map(|&p| {
                let diff = p as f32 - average_brightness;
                diff * diff
            })
            .sum::<f32>() / pixel_count;
            
        (average_brightness, variance)
    }
    
    /// Analyze quality for large images using sampling
    #[cfg(feature = "ocr")]
    fn analyze_quality_sampled(&self, img: &ImageBuffer<Luma<u8>, Vec<u8>>) -> (f32, f32) {
        let (width, height) = img.dimensions();
        let mut pixel_sum = 0u64;
        let mut sample_count = 0u32;
        
        // Sample every 10th pixel to avoid overflow and improve performance
        for y in (0..height).step_by(10) {
            for x in (0..width).step_by(10) {
                pixel_sum += img.get_pixel(x, y)[0] as u64;
                sample_count += 1;
            }
        }
        
        let average_brightness = if sample_count > 0 {
            pixel_sum as f32 / sample_count as f32
        } else {
            128.0 // Default middle brightness
        };
        
        // Calculate variance using sampled pixels
        let mut variance_sum = 0.0f32;
        for y in (0..height).step_by(10) {
            for x in (0..width).step_by(10) {
                let pixel_value = img.get_pixel(x, y)[0] as f32;
                let diff = pixel_value - average_brightness;
                variance_sum += diff * diff;
            }
        }
        
        let variance = if sample_count > 0 {
            variance_sum / sample_count as f32
        } else {
            0.0
        };
        
        (average_brightness, variance)
    }
    
    /// Estimate noise level in image
    #[cfg(feature = "ocr")]
    fn estimate_noise_level(&self, img: &ImageBuffer<Luma<u8>, Vec<u8>>) -> f32 {
        let (width, height) = img.dimensions();
        let mut noise_sum = 0.0f32;
        let mut sample_count = 0u32;
        
        // Sample every 10th pixel to estimate noise
        for y in (5..height-5).step_by(10) {
            for x in (5..width-5).step_by(10) {
                let center = img.get_pixel(x, y)[0] as f32;
                let mut neighbor_sum = 0.0f32;
                let mut neighbor_count = 0u32;
                
                // Check 3x3 neighborhood
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 { continue; }
                        let neighbor = img.get_pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32)[0] as f32;
                        neighbor_sum += neighbor;
                        neighbor_count += 1;
                    }
                }
                
                let neighbor_avg = neighbor_sum / neighbor_count as f32;
                let local_variance = (center - neighbor_avg).abs();
                noise_sum += local_variance;
                sample_count += 1;
            }
        }
        
        if sample_count > 0 {
            (noise_sum / sample_count as f32) / 255.0
        } else {
            0.0
        }
    }
    
    /// Estimate image sharpness using gradient magnitude
    #[cfg(feature = "ocr")]
    fn estimate_sharpness(&self, img: &ImageBuffer<Luma<u8>, Vec<u8>>) -> f32 {
        let (width, height) = img.dimensions();
        let mut gradient_sum = 0.0f32;
        let mut sample_count = 0u64; // Use u64 to prevent overflow
        
        // For large images, sample pixels to avoid performance issues and overflow
        let total_pixels = (width as u64) * (height as u64);
        let step_size = if total_pixels > 4_000_000 { 10 } else { 1 }; // Sample every 10th pixel for large images
        
        // Calculate gradients for interior pixels
        for y in (1..height-1).step_by(step_size) {
            for x in (1..width-1).step_by(step_size) {
                let _center = img.get_pixel(x, y)[0] as f32;
                let left = img.get_pixel(x-1, y)[0] as f32;
                let right = img.get_pixel(x+1, y)[0] as f32;
                let top = img.get_pixel(x, y-1)[0] as f32;
                let bottom = img.get_pixel(x, y+1)[0] as f32;
                
                let grad_x = (right - left) / 2.0;
                let grad_y = (bottom - top) / 2.0;
                let gradient_magnitude = (grad_x * grad_x + grad_y * grad_y).sqrt();
                
                gradient_sum += gradient_magnitude;
                sample_count += 1;
            }
        }
        
        if sample_count > 0 {
            (gradient_sum / sample_count as f32) / 255.0
        } else {
            0.0
        }
    }
    
    /// Enhanced brightness and contrast correction for dim images
    #[cfg(feature = "ocr")]
    fn enhance_brightness_and_contrast(&self, img: ImageBuffer<Luma<u8>, Vec<u8>>, stats: &ImageQualityStats, settings: &Settings) -> Result<ImageBuffer<Luma<u8>, Vec<u8>>> {
        let (width, height) = img.dimensions();
        let mut enhanced = ImageBuffer::new(width, height);
        
        // Calculate enhancement parameters based on image statistics and user settings
        let brightness_boost = if settings.ocr_brightness_boost > 0.0 {
            settings.ocr_brightness_boost  // Use user-configured value
        } else if stats.average_brightness < 50.0 {
            60.0 - stats.average_brightness  // Aggressive boost for very dim images
        } else if stats.average_brightness < 80.0 {
            30.0 - (stats.average_brightness - 50.0) * 0.5  // Moderate boost
        } else {
            0.0  // No boost needed
        };
        
        let contrast_multiplier = if settings.ocr_contrast_multiplier > 0.0 {
            settings.ocr_contrast_multiplier  // Use user-configured value
        } else if stats.contrast_ratio < 0.2 {
            2.5  // Aggressive contrast boost for flat images
        } else if stats.contrast_ratio < 0.4 {
            1.8  // Moderate contrast boost
        } else {
            1.2  // Slight boost
        };
        
        info!("Applying brightness boost: {:.1}, contrast multiplier: {:.1}", brightness_boost, contrast_multiplier);
        
        for (x, y, pixel) in img.enumerate_pixels() {
            let original_value = pixel[0] as f32;
            
            // Apply brightness and contrast enhancement
            let enhanced_value = ((original_value + brightness_boost) * contrast_multiplier).round();
            let clamped_value = enhanced_value.max(0.0).min(255.0) as u8;
            
            enhanced.put_pixel(x, y, Luma([clamped_value]));
        }
        
        Ok(enhanced)
    }
    
    /// Adaptive noise removal based on detected noise level
    #[cfg(feature = "ocr")]
    fn adaptive_noise_removal(&self, img: ImageBuffer<Luma<u8>, Vec<u8>>, stats: &ImageQualityStats, settings: &Settings) -> Result<ImageBuffer<Luma<u8>, Vec<u8>>> {
        let mut processed = img;
        
        // Use user-configured noise reduction level if specified
        let noise_level = if settings.ocr_noise_reduction_level > 0 {
            settings.ocr_noise_reduction_level
        } else if stats.noise_level > 0.2 {
            3  // Heavy noise
        } else if stats.noise_level > 0.1 {
            2  // Moderate noise
        } else {
            1  // Light noise
        };
        
        match noise_level {
            3 => {
                // Heavy noise - apply multiple filters
                processed = median_filter(&processed, 2, 2);  // Larger median filter
                processed = gaussian_blur_f32(&processed, 0.8);  // More blur
                info!("Applied heavy noise reduction");
            },
            2 => {
                // Moderate noise
                processed = median_filter(&processed, 1, 1);
                processed = gaussian_blur_f32(&processed, 0.5);
                info!("Applied moderate noise reduction");
            },
            1 | _ => {
                // Light noise or clean image
                processed = median_filter(&processed, 1, 1);
                info!("Applied light noise reduction");
            }
        }
        
        Ok(processed)
    }
    
    /// Adaptive contrast enhancement based on image quality
    #[cfg(feature = "ocr")]
    fn adaptive_contrast_enhancement(&self, img: ImageBuffer<Luma<u8>, Vec<u8>>, stats: &ImageQualityStats, settings: &Settings) -> Result<ImageBuffer<Luma<u8>, Vec<u8>>> {
        // Choose threshold size based on image dimensions and quality
        let (width, height) = img.dimensions();
        let min_dimension = width.min(height);
        
        // Check if image is too large for safe adaptive threshold processing
        // The integral image calculation can overflow with large images
        if width as u64 * height as u64 > 1_500_000 {
            info!("Image too large for adaptive threshold ({}x{}), using alternative contrast enhancement", width, height);
            return self.apply_alternative_contrast_enhancement(img, stats, settings);
        }
        
        let threshold_size = if settings.ocr_adaptive_threshold_window_size > 0 {
            // Use user-configured window size
            settings.ocr_adaptive_threshold_window_size as u32
        } else if stats.contrast_ratio < 0.2 {
            // Low contrast - use smaller windows for more aggressive local adaptation
            (min_dimension / 20).max(11).min(31)
        } else {
            // Good contrast - use larger windows
            (min_dimension / 15).max(15).min(41)
        };
        
        // Ensure odd number for threshold size
        let threshold_size = if threshold_size % 2 == 0 { threshold_size + 1 } else { threshold_size };
        
        info!("Applying adaptive threshold with window size: {}", threshold_size);
        
        // Wrap in panic-safe block to catch overflow errors
        let enhanced = catch_unwind(AssertUnwindSafe(|| {
            adaptive_threshold(&img, threshold_size, 0) // delta 0 = block mean, as imageproc < 0.27
        }));
        
        match enhanced {
            Ok(result) => Ok(result),
            Err(_) => {
                warn!("Adaptive threshold panicked (likely overflow), using alternative method");
                self.apply_alternative_contrast_enhancement(img, stats, settings)
            }
        }
    }
    
    /// Alternative contrast enhancement for large images to avoid overflow
    #[cfg(feature = "ocr")]
    fn apply_alternative_contrast_enhancement(&self, img: ImageBuffer<Luma<u8>, Vec<u8>>, stats: &ImageQualityStats, settings: &Settings) -> Result<ImageBuffer<Luma<u8>, Vec<u8>>> {
        let (width, height) = img.dimensions();
        let mut enhanced = ImageBuffer::new(width, height);
        
        // Use histogram equalization instead of adaptive threshold for large images
        if settings.ocr_histogram_equalization {
            info!("Applying histogram equalization for contrast enhancement (user enabled)");
        } else {
            info!("Applying histogram equalization for contrast enhancement (fallback)");
        }
        
        // Calculate histogram using u64 to prevent overflow
        let mut histogram = [0u64; 256];
        for pixel in img.pixels() {
            histogram[pixel[0] as usize] += 1;
        }
        
        // Calculate cumulative distribution function
        let total_pixels = (width as u64) * (height as u64);
        let mut cdf = [0u64; 256];
        cdf[0] = histogram[0];
        for i in 1..256 {
            cdf[i] = cdf[i - 1] + histogram[i];
        }
        
        // Create lookup table for histogram equalization
        let mut lookup = [0u8; 256];
        for i in 0..256 {
            if cdf[i] > 0 {
                lookup[i] = ((cdf[i] as f64 / total_pixels as f64) * 255.0) as u8;
            }
        }
        
        // Apply histogram equalization
        for (x, y, pixel) in img.enumerate_pixels() {
            let old_value = pixel[0];
            let new_value = lookup[old_value as usize];
            enhanced.put_pixel(x, y, Luma([new_value]));
        }
        
        // Apply additional contrast stretching if needed
        if stats.contrast_ratio < 0.3 {
            enhanced = self.apply_contrast_stretching(enhanced)?;
        }
        
        Ok(enhanced)
    }
    
    /// Apply contrast stretching to improve dynamic range
    #[cfg(feature = "ocr")]
    fn apply_contrast_stretching(&self, img: ImageBuffer<Luma<u8>, Vec<u8>>) -> Result<ImageBuffer<Luma<u8>, Vec<u8>>> {
        let (width, height) = img.dimensions();
        let mut enhanced = ImageBuffer::new(width, height);
        
        // Find min and max values
        let mut min_val = 255u8;
        let mut max_val = 0u8;
        
        for pixel in img.pixels() {
            let val = pixel[0];
            min_val = min_val.min(val);
            max_val = max_val.max(val);
        }
        
        // Avoid division by zero
        if max_val == min_val {
            return Ok(img);
        }
        
        let range = max_val - min_val;
        
        // Apply contrast stretching
        for (x, y, pixel) in img.enumerate_pixels() {
            let old_value = pixel[0];
            let new_value = (((old_value - min_val) as f32 / range as f32) * 255.0) as u8;
            enhanced.put_pixel(x, y, Luma([new_value]));
        }
        
        Ok(enhanced)
    }
    
    /// Sharpen blurry images
    #[cfg(feature = "ocr")]
    fn sharpen_image(&self, img: ImageBuffer<Luma<u8>, Vec<u8>>, settings: &Settings) -> Result<ImageBuffer<Luma<u8>, Vec<u8>>> {
        let (width, height) = img.dimensions();
        let mut sharpened = ImageBuffer::new(width, height);
        
        // Edge-enhancing kernel scaled by the owner's sharpening strength
        let kernel = super::tesseract_params::sharpening_kernel(settings.ocr_sharpening_strength);
        
        for y in 1..height-1 {
            for x in 1..width-1 {
                let mut sum = 0.0;
                
                for ky in 0..3 {
                    for kx in 0..3 {
                        let px = img.get_pixel(x + kx - 1, y + ky - 1)[0] as f32;
                        sum += px * kernel[ky as usize][kx as usize];
                    }
                }
                
                let sharpened_value = sum.round().max(0.0).min(255.0) as u8;
                sharpened.put_pixel(x, y, Luma([sharpened_value]));
            }
        }
        
        // Copy border pixels
        for y in 0..height {
            for x in 0..width {
                if x == 0 || x == width-1 || y == 0 || y == height-1 {
                    sharpened.put_pixel(x, y, *img.get_pixel(x, y));
                }
            }
        }
        
        info!("Applied image sharpening");
        Ok(sharpened)
    }
    
    /// Apply morphological operations for text clarity
    #[cfg(feature = "ocr")]
    fn apply_morphological_operations(&self, img: ImageBuffer<Luma<u8>, Vec<u8>>) -> Result<ImageBuffer<Luma<u8>, Vec<u8>>> {
        // Apply opening to remove small noise
        let opened = open(&img, Norm::LInf, 1);
        
        // Apply closing to fill small gaps in text
        let closed = close(&opened, Norm::LInf, 1);
        
        Ok(closed)
    }
    
    /// Resolve file path to actual location, handling both old and new directory structures
    async fn resolve_file_path(&self, file_path: &str) -> Result<String> {
        // Use the FileService's resolve_file_path method
        self.file_service.resolve_file_path(file_path).await
    }

    /// Extract text from any supported file type with enhanced logging
    pub async fn extract_text_with_context(&self, file_path: &str, mime_type: &str, filename: &str, file_size: i64, settings: &Settings, progress_callback: Option<ProgressCallback>) -> Result<OcrResult> {
        // Format file size for better readability
        let file_size_mb = file_size as f64 / (1024.0 * 1024.0);

        info!(
            "Starting OCR extraction | File: '{}' | Type: {} | Size: {:.2} MB | Path: {}",
            filename, mime_type, file_size_mb, file_path
        );

        // The owner's OCR timeout bounds the whole extraction, whichever engine runs; a document
        // of many pages gets it once for every so many of them
        let local = with_ocr_timeout(ocr_time_limit(settings, 1), self.local_copy(file_path)).await?;
        let pages = self.page_count(local.path(), mime_type).await;
        with_ocr_timeout(
            ocr_time_limit(settings, pages),
            self.extract_text_from_local_path(local.path(), mime_type, settings, progress_callback),
        )
        .await
    }

    /// How many pages will have to be read; 1 for files without any.
    #[cfg(feature = "ocr")]
    async fn page_count(&self, local_path: &str, mime_type: &str) -> usize {
        match mime_type {
            "application/pdf" => self.get_pdf_page_count(local_path).await.unwrap_or(1),
            "image/tiff" => tokio::fs::read(local_path).await.map_or(1, |data| tiff_pages::page_offsets(&data).len()),
            _ => 1,
        }
    }

    #[cfg(not(feature = "ocr"))]
    async fn page_count(&self, _local_path: &str, _mime_type: &str) -> usize {
        1
    }

    /// Where the extractors, which read the local file system, find the file: files in a remote
    /// storage backend (s3://...) are downloaded to a temp file first.
    async fn local_copy(&self, file_path: &str) -> Result<LocalFile> {
        if !file_path.starts_with("s3://") {
            return Ok(LocalFile::Stored(self.resolve_file_path(file_path).await?));
        }
        let data = self.file_service.read_file(file_path).await?;
        let extension = std::path::Path::new(file_path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin");
        tokio::fs::create_dir_all(&self.temp_dir).await?;
        let copy = TempPath::unique(&self.temp_dir, "ocr_download", extension);
        tokio::fs::write(copy.as_str(), &data).await?;
        Ok(LocalFile::Downloaded(copy))
    }

    /// Extract text from Office documents (DOCX, DOC, Excel) using XML extraction
    pub async fn extract_text_from_office(&self, file_path: &str, mime_type: &str, settings: &Settings) -> Result<OcrResult> {
        let start_time = std::time::Instant::now();
        info!("Extracting text from Office document: {} (type: {})", file_path, mime_type);
        
        // Check file size before processing
        let metadata = tokio::fs::metadata(file_path).await?;
        let file_size = metadata.len();
        
        if file_size > self.max_office_document_size {
            return Err(anyhow!(
                "Office document too large: {:.1} MB (max: {:.1} MB). Consider converting to PDF or splitting the document.",
                file_size as f64 / (1024.0 * 1024.0),
                self.max_office_document_size as f64 / (1024.0 * 1024.0)
            ));
        }
        
        // Use XML extraction as the primary method
        let xml_extractor = XmlOfficeExtractor::new(self.temp_dir.clone());
        let timeout_seconds = settings.office_extraction_timeout_seconds.max(1) as u64;
        let xml_result = xml_extractor
            .extract_text_from_office_with_timeout(file_path, mime_type, timeout_seconds)
            .await?;
        
        let total_time = start_time.elapsed().as_millis() as u64;
        
        info!(
            "Office document extraction completed: {} words in {}ms using XML extraction", 
            xml_result.word_count, 
            total_time
        );
        
        // Convert OfficeExtractionResult to OcrResult for backward compatibility
        Ok(OcrResult {
            text: xml_result.text,
            confidence: xml_result.confidence,
            processing_time_ms: xml_result.processing_time_ms,
            word_count: xml_result.word_count,
            preprocessing_applied: vec![format!("XML extraction - {}", xml_result.extraction_method)],
            processed_image_path: None,
        })
    }

    /// Extract text from any supported file type
    pub async fn extract_text(&self, file_path: &str, mime_type: &str, settings: &Settings, progress_callback: Option<ProgressCallback>) -> Result<OcrResult> {
        let local = self.local_copy(file_path).await?;
        self.extract_text_from_local_path(local.path(), mime_type, settings, progress_callback)
            .await
    }

    /// Run the type-specific extractors against a path on the local filesystem.
    async fn extract_text_from_local_path(&self, resolved_path: &str, mime_type: &str, settings: &Settings, progress_callback: Option<ProgressCallback>) -> Result<OcrResult> {
        // Web pages and XML are stored under the generic type so that no browser runs them;
        // the extension still says what they are.
        let by_extension = (mime_type == "application/octet-stream")
            .then(|| mime_guess::from_path(resolved_path).first_raw())
            .flatten()
            .filter(|mime| text_formats::is_text(mime));
        let mime_type = by_extension.unwrap_or(mime_type);
        match mime_type {
            "application/pdf" => {
                #[cfg(feature = "ocr")]
                {
                    self.extract_text_from_pdf(&resolved_path, settings, progress_callback).await
                }
                #[cfg(not(feature = "ocr"))]
                {
                    Err(anyhow::anyhow!("OCR feature not enabled"))
                }
            }
            mime if mime.starts_with("image/") => {
                #[cfg(feature = "ocr")]
                {
                    if mime == "image/tiff" {
                        return self.extract_text_from_tiff(resolved_path, settings, progress_callback).await;
                    }
                    self.extract_text_from_image(&resolved_path, settings).await
                }
                #[cfg(not(feature = "ocr"))]
                {
                    Err(anyhow::anyhow!("OCR feature not enabled"))
                }
            }
            mime if text_formats::is_text(mime) => {
                let start_time = std::time::Instant::now();
                let trimmed_text = text_formats::read(resolved_path, mime).await?;
                let processing_time = start_time.elapsed().as_millis() as u64;
                let word_count = self.count_words_safely(&trimmed_text);
                
                Ok(OcrResult {
                    text: trimmed_text,
                    confidence: 100.0, // Plain text is 100% confident
                    processing_time_ms: processing_time,
                    word_count,
                    preprocessing_applied: vec!["Plain text read".to_string()],
                    processed_image_path: None, // No image processing for plain text
                })
            }
            // Handle Office document formats
            mime if text_formats::is_slides_or_open_document(mime) || matches!(mime, 
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document" |
                "application/msword" |
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            ) => {
                // extract_text_from_office now returns OcrResult directly
                self.extract_text_from_office(&resolved_path, mime, settings).await
            }
            _ => Err(anyhow::anyhow!("Unsupported file type: {}", mime_type)),
        }
    }
    
    /// Count the words of a text, estimating them in one long string without spaces
    #[cfg(feature = "ocr")]
    pub fn count_words_safely(&self, text: &str) -> usize {
        let whitespace_words = text.split_whitespace().count();
        
        // If we have exactly 1 "word" but it's very long (likely continuous text), try enhanced detection
        // OR if we have no whitespace words but text exists
        let is_continuous_text = whitespace_words == 1 && text.len() > 15; // 15+ chars suggests it might be continuous
        let is_no_words = whitespace_words == 0 && !text.trim().is_empty();
        
        if is_continuous_text || is_no_words {
            // Count total alphanumeric characters first
            let alphanumeric_chars = text.chars().filter(|c| c.is_alphanumeric()).count();
            
            // If no alphanumeric content, it's pure punctuation/symbols
            if alphanumeric_chars == 0 {
                return 0;
            }
            
            // For continuous text, look for word boundaries using multiple strategies
            let mut word_count = 0;
            
            // Strategy 1: Count transitions from lowercase to uppercase (camelCase detection)
            let chars: Vec<char> = text.chars().collect();
            let mut camel_transitions = 0;
            
            for i in 1..chars.len() {
                let prev_char = chars[i-1];
                let curr_char = chars[i];
                
                // Count transitions from lowercase letter to uppercase letter
                if prev_char.is_lowercase() && curr_char.is_uppercase() {
                    camel_transitions += 1;
                }
                // Count transitions from letter to digit or digit to letter
                else if (prev_char.is_alphabetic() && curr_char.is_numeric()) ||
                        (prev_char.is_numeric() && curr_char.is_alphabetic()) {
                    camel_transitions += 1;
                }
            }
            
            // If we found camelCase transitions, estimate words
            if camel_transitions > 0 {
                word_count = camel_transitions + 1; // +1 for the first word
            }
            
            // Strategy 2: If no camelCase detected, estimate based on character count
            if word_count == 0 {
                // Estimate based on typical word length (4-6 characters per word)
                word_count = (alphanumeric_chars / 5).max(1);
            }
            
            word_count
        } else {
            whitespace_words
        }
    }
    
    /// Validate OCR result quality
    #[cfg(feature = "ocr")]
    pub fn validate_ocr_quality(&self, result: &OcrResult, settings: &Settings) -> Result<(), String> {
        // Hard reject completely unreliable OCR (likely corrupted/garbage)
        const HARD_MINIMUM_CONFIDENCE: f32 = 5.0;
        if result.confidence < HARD_MINIMUM_CONFIDENCE {
            return Err(format!(
                "OCR confidence critically low: {:.1}% (absolute minimum: {:.1}%) - likely corrupted input",
                result.confidence,
                HARD_MINIMUM_CONFIDENCE
            ));
        }

        // Log warning for low confidence instead of rejecting
        if result.confidence < settings.ocr_min_confidence {
            warn!(
                "OCR confidence below recommended threshold: {:.1}% (recommended: {:.1}%) - accepting but flagging for review",
                result.confidence,
                settings.ocr_min_confidence
            );
        }

        // Check empty text FIRST (before word count check)
        let total_chars = result.text.len();
        if total_chars == 0 {
            return Err("OCR result contains no characters".to_string());
        }

        // THEN check word count
        if result.word_count == 0 {
            return Err("No words detected in OCR output".to_string());
        }

        // Count valuable content: letters + digits (explicitly treating digits as good content)
        let content_chars = result.text.chars().filter(|c| c.is_alphanumeric()).count();
        let content_ratio = content_chars as f32 / total_chars as f32;

        // Only reject if >90% symbols (likely OCR garbage)
        // This allows bills/receipts/invoices with numbers and formatting characters
        const MIN_CONTENT_RATIO: f32 = 0.10;
        if content_ratio < MIN_CONTENT_RATIO {
            let symbol_ratio = 1.0 - content_ratio;
            return Err(format!(
                "OCR result has too little meaningful content: {:.1}% content (letters+digits), {:.1}% symbols/formatting (minimum content: {:.1}%)",
                content_ratio * 100.0,
                symbol_ratio * 100.0,
                MIN_CONTENT_RATIO * 100.0
            ));
        }

        // Log info for documents with reasonable content
        debug!(
            "OCR validation passed: {:.1}% confidence, {} words, {:.1}% content (letters+digits)",
            result.confidence,
            result.word_count,
            content_ratio * 100.0
        );

        Ok(())
    }
}

#[cfg(not(feature = "ocr"))]
impl EnhancedOcrService {
    pub async fn extract_text_from_image(&self, _file_path: &str, _settings: &Settings) -> Result<OcrResult> {
        Err(anyhow::anyhow!("OCR feature not enabled"))
    }
    
    pub async fn extract_text_from_pdf(&self, _file_path: &str, _settings: &Settings, _progress_callback: Option<ProgressCallback>) -> Result<OcrResult> {
        Err(anyhow::anyhow!("OCR feature not enabled"))
    }
    
    
    pub fn validate_ocr_quality(&self, _result: &OcrResult, _settings: &Settings) -> Result<(), String> {
        Err("OCR feature not enabled".to_string())
    }

    pub fn count_words_safely(&self, text: &str) -> usize {
        // Simple word count for non-OCR builds
        text.split_whitespace().count()
    }
}

/// Check if the given bytes represent a valid PDF file
/// Handles PDFs with leading null bytes or whitespace
pub(super) fn is_valid_pdf(data: &[u8]) -> bool {
    if data.len() < 5 {
        return false;
    }
    
    // Find the first occurrence of "%PDF-" in the first 1KB of the file
    // Some PDFs have leading null bytes or other metadata
    let search_limit = data.len().min(1024);
    let search_data = &data[0..search_limit];
    
    for i in 0..=search_limit.saturating_sub(5) {
        if &search_data[i..i+5] == b"%PDF-" {
            return true;
        }
    }
    
    false
}

#[cfg(all(test, feature = "ocr"))]
#[path = "enhanced_temp_files_tests.rs"]
mod temp_files_tests;

#[cfg(all(test, feature = "ocr"))]
#[path = "pages_tests.rs"]
mod pages_tests;
