//! The sizes a picture is shown in, made once and kept next to the thumbnails.

use std::io::Cursor;
use std::path::PathBuf;

use anyhow::Result;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use utoipa::ToSchema;
use uuid::Uuid;

use super::decode;
use crate::services::file_service::FileService;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    /// For a grid.
    #[default]
    Thumb,
    /// For a whole screen.
    Large,
}

impl Size {
    pub const ALL: [Size; 2] = [Size::Thumb, Size::Large];

    /// Longest side in pixels, and JPEG quality.
    fn limits(self) -> (u32, u8) {
        match self {
            Size::Thumb => (512, 80),
            Size::Large => (2048, 86),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Size::Thumb => "thumb",
            Size::Large => "large",
        }
    }
}

/// Pictures opened at once because someone wants to see them; each takes hundreds of megabytes.
static BUSY: Semaphore = Semaphore::const_new(2);

/// Names of the files kept for a document, for deleting them with it.
pub fn file_names(document_id: Uuid) -> [String; 2] {
    Size::ALL.map(|size| file_name(document_id, size))
}

fn file_name(document_id: Uuid, size: Size) -> String {
    format!("{document_id}_photo_{}.jpg", size.name())
}

fn path(files: &FileService, document_id: Uuid, size: Size) -> PathBuf {
    files
        .get_thumbnails_path()
        .join(file_name(document_id, size))
}

/// The picture in one size, as JPEG.
pub async fn rendition(
    files: &FileService,
    document_id: Uuid,
    file_path: &str,
    size: Size,
) -> Result<Vec<u8>> {
    if let Ok(kept) = tokio::fs::read(path(files, document_id, size)).await {
        return Ok(kept);
    }
    let _turn = BUSY.acquire().await?;
    // Whoever had the turn before may have made it.
    if let Ok(kept) = tokio::fs::read(path(files, document_id, size)).await {
        return Ok(kept);
    }
    let data = files.read_file(file_path).await?;
    let made = tokio::task::spawn_blocking(move || anyhow::Ok(make_all(&decode::upright(&data)?)))
        .await??;
    let [thumb, large] = keep(files, document_id, made).await?;
    Ok(match size {
        Size::Thumb => thumb,
        Size::Large => large,
    })
}

/// Every size, smallest first.
pub fn make_all(picture: &DynamicImage) -> Result<[Vec<u8>; 2]> {
    let large = fit(picture, Size::Large);
    let thumb = fit(&large, Size::Thumb);
    Ok([
        jpeg(&thumb, Size::Thumb.limits().1)?,
        jpeg(&large, Size::Large.limits().1)?,
    ])
}

/// Writes what [`make_all`] made, whole files only.
pub async fn keep(
    files: &FileService,
    document_id: Uuid,
    made: Result<[Vec<u8>; 2]>,
) -> Result<[Vec<u8>; 2]> {
    let made = made?;
    tokio::fs::create_dir_all(files.get_thumbnails_path()).await?;
    for (size, data) in Size::ALL.into_iter().zip(&made) {
        let target = path(files, document_id, size);
        let part = target.with_extension(format!("{}.part", Uuid::new_v4().simple()));
        tokio::fs::write(&part, data).await?;
        tokio::fs::rename(&part, &target).await?;
    }
    Ok(made)
}

/// Removes them again, for a document that was deleted meanwhile.
pub async fn discard(files: &FileService, document_id: Uuid) {
    for size in Size::ALL {
        let _ = tokio::fs::remove_file(path(files, document_id, size)).await;
    }
}

fn fit(picture: &DynamicImage, size: Size) -> DynamicImage {
    let (side, _) = size.limits();
    if picture.width().max(picture.height()) <= side {
        return picture.clone();
    }
    // Averaging down first keeps a 50-megapixel picture from taking seconds.
    let nearly = picture.thumbnail(side * 2, side * 2);
    let nearly = if nearly.width() < picture.width() {
        nearly
    } else {
        picture.clone()
    };
    nearly.resize(side, side, FilterType::CatmullRom)
}

/// JPEG on white: it has no transparency.
pub fn jpeg(picture: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    encode(&flat(picture), quality)
}

fn encode(picture: &RgbImage, quality: u8) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    picture.write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality))?;
    Ok(out.into_inner())
}

fn flat(picture: &DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let rgba = picture.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let on_white = |c: u8| {
            let a = u16::from(a);
            ((u16::from(c) * a + 255 * (255 - a)) / 255) as u8
        };
        Rgb([on_white(r), on_white(g), on_white(b)])
    })
}

/// A square around part of a picture, given as shares of its sides, as JPEG. For a face.
pub fn portrait(picture: &[u8], [x, y, w, h]: [f32; 4]) -> Result<Vec<u8>> {
    const SIDE: u32 = 240;
    const AROUND: f32 = 1.7;
    let picture = image::load_from_memory(picture)?;
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    let side = (w * width).max(h * height) * AROUND;
    let side = side.min(width).min(height).max(1.0);
    let start = |centre: f32, whole: f32| (centre * whole - side / 2.0).clamp(0.0, whole - side);
    let (left, top) = (start(x + w / 2.0, width), start(y + h / 2.0, height));
    let square = picture.view(left as u32, top as u32, side as u32, side as u32);
    let square = DynamicImage::from(square.to_image());
    encode(
        &square
            .resize_exact(SIDE, SIDE, FilterType::Triangle)
            .to_rgb8(),
        85,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn sizes_are_limits_not_targets() {
        let sides = |width, height| {
            let made = make_all(&DynamicImage::new_rgb8(width, height)).unwrap();
            made.map(|jpeg| image::load_from_memory(&jpeg).unwrap().dimensions())
        };
        assert_eq!(sides(4000, 3000), [(512, 384), (2048, 1536)]);
        assert_eq!(sides(300, 200), [(300, 200), (300, 200)]);
        assert_eq!(sides(900, 3000), [(154, 512), (614, 2048)]);
    }

    #[test]
    fn transparent_is_white() {
        let clear = image::RgbaImage::from_pixel(20, 20, Rgba([0, 0, 0, 0]));
        let [thumb, _] = make_all(&DynamicImage::ImageRgba8(clear)).unwrap();
        let shown = image::load_from_memory(&thumb).unwrap().to_rgb8();
        assert!(shown.get_pixel(10, 10).0.iter().all(|c| *c > 250));
    }

    #[test]
    fn a_portrait_stays_inside_the_picture() {
        let [_, large] = make_all(&DynamicImage::new_rgb8(400, 300)).unwrap();
        for face in [
            [0.0, 0.0, 0.1, 0.1],
            [0.9, 0.9, 0.1, 0.1],
            [0.0, 0.0, 1.0, 1.0],
            [-0.1, 0.5, 0.2, 0.3],
        ] {
            let made = portrait(&large, face).unwrap();
            let sides = image::load_from_memory(&made).unwrap().dimensions();
            assert_eq!(sides, (240, 240), "{face:?}");
        }
    }
}
