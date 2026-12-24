//! Pictures as pixels, the right way up. Phones store what the sensor saw and note how they were
//! held; everything that looks at pixels goes through here so it sees what a person would.

use std::io::{Cursor, ErrorKind};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};
use image::metadata::Orientation;
use image::{DynamicImage, ImageReader};
#[cfg(feature = "ocr")]
use image::{Rgb, RgbImage};

use super::exif;
use crate::utils::temp_files::{TempDir, TempPath};

/// More than the 108 megapixels of large phone pictures; so many take 400 MB while they are
/// looked at. A small file can claim to have any number.
const MAX_PIXELS: u64 = 130_000_000;
/// A converter that takes longer hangs.
const CONVERSION: Duration = Duration::from_secs(60);

/// The programs of libheif that write a HEIC picture as JPEG, by the names distributions give it.
const HEIF_CONVERTERS: [&str; 2] = ["heif-convert", "heif-dec"];

/// Whether these bytes are HEIC, HEIF or AVIF, which need libheif.
pub fn is_heif(data: &[u8]) -> bool {
    const BRANDS: [&[u8; 4]; 9] = [
        b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1", b"avif", b"avis",
    ];
    data.get(4..8) == Some(b"ftyp")
        && data
            .get(8..12)
            .is_some_and(|brand| BRANDS.iter().any(|b| *b == brand))
}

/// The picture as a person sees it.
pub fn upright(data: &[u8]) -> Result<DynamicImage> {
    if is_heif(data) {
        // libheif turns the picture itself.
        return through_libheif(data);
    }
    let mut picture = open(data)?;
    if let Some(orientation) = turn(data) {
        picture.apply_orientation(orientation);
    }
    Ok(picture)
}

/// How the picture has to be turned, when it does.
fn turn(data: &[u8]) -> Option<Orientation> {
    exif::orientation(data)
        .and_then(Orientation::from_exif)
        .filter(|o| *o != Orientation::NoTransforms)
}

/// A copy of the picture at `path` that programs without a notion of orientation or HEIC can
/// read, or `None` when the file itself will do.
pub async fn readable_copy(
    path: String,
    temp_dir: &str,
    turn_upright: bool,
) -> Result<Option<TempPath>> {
    let temp_dir = temp_dir.to_string();
    tokio::task::spawn_blocking(move || copy_readable(&path, &temp_dir, turn_upright)).await?
}

fn copy_readable(path: &str, temp_dir: &str, turn_upright: bool) -> Result<Option<TempPath>> {
    let data = std::fs::read(path).with_context(|| format!("reading {path}"))?;
    if !is_heif(&data) && (!turn_upright || turn(&data).is_none()) {
        return Ok(None);
    }
    let copy = TempPath::unique(temp_dir, "upright", "png");
    upright(&data)?.save(copy.as_str())?;
    Ok(Some(copy))
}

/// The picture in the file at `path`, on white where it is transparent.
#[cfg(feature = "ocr")]
pub(crate) fn picture_at(path: &str) -> Result<RgbImage> {
    let picture = open(&std::fs::read(path).with_context(|| format!("reading {path}"))?)?;
    if !picture.color().has_alpha() {
        return Ok(picture.into_rgb8());
    }
    let on_white = |colour: u8, alpha: u8| {
        let (colour, alpha) = (u32::from(colour), u32::from(alpha));
        ((colour * alpha + 255 * (255 - alpha)) / 255) as u8
    };
    let picture = picture.into_rgba8();
    Ok(RgbImage::from_fn(
        picture.width(),
        picture.height(),
        |x, y| {
            let [red, green, blue, alpha] = picture.get_pixel(x, y).0;
            Rgb([red, green, blue].map(|colour| on_white(colour, alpha)))
        },
    ))
}

/// Reads a picture unless it would take too much memory.
fn open(data: &[u8]) -> Result<DynamicImage> {
    let reader = || ImageReader::new(Cursor::new(data)).with_guessed_format();
    let (width, height) = reader()?.into_dimensions()?;
    ensure!(
        u64::from(width) * u64::from(height) <= MAX_PIXELS,
        "{width} by {height} pixels are too many"
    );
    Ok(reader()?.decode()?)
}

fn through_libheif(data: &[u8]) -> Result<DynamicImage> {
    let dir = TempDir::create(&crate::config::temp_dir_string(), "photo")?;
    // Of several pictures in one file, the first is written with a number.
    let [source, target, first, log] =
        ["photo.heic", "photo.jpg", "photo-1.jpg", "log"].map(|name| dir.path().join(name));
    std::fs::write(&source, data)?;
    for program in HEIF_CONVERTERS {
        let started = Command::new(program)
            .args(["-q", "95"])
            .args([&source, &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log)?)
            .spawn();
        let mut converter = match started {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            started => started.context(program)?,
        };
        let done = wait(&mut converter, CONVERSION).context(program)?;
        return match [target, first].iter().find(|file| file.exists()) {
            Some(written) if done.success() => open(&std::fs::read(written)?),
            _ => bail!(
                "{program} could not read the picture: {}",
                String::from_utf8_lossy(&std::fs::read(&log)?).trim()
            ),
        };
    }
    bail!("HEIC pictures need heif-convert (the package libheif-examples)")
}

/// Waits for a program to end, and ends it when that takes longer than `most`.
fn wait(program: &mut Child, most: Duration) -> Result<ExitStatus> {
    let started = Instant::now();
    loop {
        if let Some(status) = program.try_wait()? {
            return Ok(status);
        }
        if started.elapsed() > most {
            program.kill()?;
            program.wait()?;
            bail!("stopped after {} seconds", most.as_secs());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    #[test]
    fn a_small_file_with_too_many_pixels_is_not_opened() {
        let error = upright(&png_header(23_000, 23_000)).unwrap_err();
        assert!(error.to_string().contains("too many"), "{error:#}");
    }

    #[test]
    #[cfg(feature = "ocr")]
    fn what_is_transparent_becomes_white_paper() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sign.png");
        let mut sign = image::RgbaImage::new(3, 1);
        sign.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        sign.put_pixel(2, 0, image::Rgba([0, 0, 0, 51]));
        sign.save(&path).unwrap();
        let picture = picture_at(path.to_str().unwrap()).unwrap();
        assert_eq!(picture.into_raw(), [255, 255, 255, 0, 0, 0, 204, 204, 204]);
    }

    /// The start of a grey PNG of this size, up to where the pixels would come.
    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut chunk = b"IHDR".to_vec();
        chunk.extend(width.to_be_bytes());
        chunk.extend(height.to_be_bytes());
        chunk.extend([8, 0, 0, 0, 0]);
        let mut file = b"\x89PNG\r\n\x1a\n\0\0\0\x0d".to_vec();
        file.extend(&chunk);
        file.extend(crc32(&chunk).to_be_bytes());
        // An empty data chunk: readers look for it before they tell the size.
        file.extend([0, 0, 0, 0]);
        file.extend(b"IDAT");
        file.extend(crc32(b"IDAT").to_be_bytes());
        file
    }

    fn crc32(data: &[u8]) -> u32 {
        !data.iter().fold(!0u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
            })
        })
    }

    #[test]
    fn a_program_that_hangs_is_stopped() {
        let mut sleeper = Command::new("sleep").arg("30").spawn().unwrap();
        let started = Instant::now();
        assert!(wait(&mut sleeper, Duration::from_millis(100)).is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
        let mut quick = Command::new("true").spawn().unwrap();
        assert!(wait(&mut quick, CONVERSION).unwrap().success());
    }

    fn file(name: &str) -> Vec<u8> {
        std::fs::read(format!("test_files/{name}")).unwrap()
    }

    /// The pictures are 100 by 50 before turning; see the names for how they were held.
    #[test]
    fn every_orientation_comes_out_upright() {
        let plain = upright(&file("exif_orientation_1_normal.jpg")).unwrap();
        let (width, height) = plain.dimensions();
        for (name, turned) in [
            ("exif_orientation_2_flip_horizontal.jpg", false),
            ("exif_orientation_3_rotate_180.jpg", false),
            ("exif_orientation_4_flip_vertical.jpg", false),
            ("exif_orientation_5_transpose.jpg", true),
            ("exif_orientation_6_rotate_90_cw.jpg", true),
            ("exif_orientation_7_transverse.jpg", true),
            ("exif_orientation_8_rotate_270_cw.jpg", true),
        ] {
            let expected = if turned {
                (height, width)
            } else {
                (width, height)
            };
            let data = file(name);
            assert_eq!(upright(&data).unwrap().dimensions(), expected, "{name}");
        }
    }

    #[test]
    fn a_copy_is_made_only_when_the_file_is_not_readable_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().to_str().unwrap();
        let copy = |name: &str, turn| {
            let path = format!("test_files/{name}");
            copy_readable(&path, dir, turn).unwrap()
        };
        assert!(copy("exif_orientation_1_normal.jpg", true).is_none());
        assert!(copy("exif_orientation_6_rotate_90_cw.jpg", false).is_none());
        let turned = copy("exif_orientation_6_rotate_90_cw.jpg", true).unwrap();
        let before = image::open("test_files/exif_orientation_6_rotate_90_cw.jpg").unwrap();
        let after = image::open(turned.as_str()).unwrap();
        assert_eq!(after.dimensions(), (before.height(), before.width()));
    }

    #[test]
    fn heif_is_told_by_its_first_bytes() {
        assert!(is_heif(b"\0\0\0\x18ftypheic\0\0\0\0"));
        assert!(!is_heif(b"\0\0\0\x18ftypmp42\0\0\0\0"));
        assert!(!is_heif(&file("exif_orientation_1_normal.jpg")));
        assert!(!is_heif(b"ftyp"));
    }

    #[test]
    fn what_is_not_a_picture_is_refused() {
        assert!(upright(b"not a picture").is_err());
        assert!(upright(b"").is_err());
    }
}
