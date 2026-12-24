//! The pages of a TIFF file. Tesseract and the image library both read only the first.
//!
//! Every page has a directory, and the file's header points to the first page's. Pointing it to
//! another page's makes that page the first, without knowing anything about how it is compressed.

/// Pages read from one file; a longer chain is damage or malice.
const MAX_PAGES: usize = 2000;

/// How the numbers of a TIFF file are written.
#[derive(Clone, Copy)]
struct Layout {
    little_endian: bool,
    /// BigTIFF: offsets of eight bytes instead of four.
    big: bool,
}

impl Layout {
    fn of(data: &[u8]) -> Option<Self> {
        let little_endian = match data.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let mut layout = Self {
            little_endian,
            big: false,
        };
        layout.big = match layout.number(data, 2, 2)? {
            42 => false,
            43 => true,
            _ => return None,
        };
        Some(layout)
    }

    /// The number written in the `size` bytes at `at`.
    fn number(self, data: &[u8], at: u64, size: usize) -> Option<u64> {
        let start = usize::try_from(at).ok()?;
        let bytes = data.get(start..start.checked_add(size)?)?;
        let add = |sum: u64, byte: &u8| (sum << 8) | u64::from(*byte);
        Some(if self.little_endian {
            bytes.iter().rev().fold(0, add)
        } else {
            bytes.iter().fold(0, add)
        })
    }

    /// Where the header holds the offset of the first page's directory, and its size.
    fn first_offset(self) -> (usize, usize) {
        if self.big {
            (8, 8)
        } else {
            (4, 4)
        }
    }
}

/// Where the directory of each page starts; empty when `data` is no TIFF file. Reduced copies of
/// a page, kept as its preview, are not pages.
pub(super) fn page_offsets(data: &[u8]) -> Vec<u64> {
    let mut pages = Vec::new();
    let Some(layout) = Layout::of(data) else {
        return pages;
    };
    let (at, size) = layout.first_offset();
    let mut seen = std::collections::HashSet::new();
    let mut next = layout.number(data, at as u64, size);
    while let Some(offset) = next.filter(|offset| *offset != 0) {
        if !seen.insert(offset) || seen.len() > MAX_PAGES {
            break;
        }
        let Some((is_preview, following)) = read_directory(layout, data, offset) else {
            break;
        };
        if !is_preview {
            pages.push(offset);
        }
        next = following;
    }
    pages
}

/// Whether the directory at `offset` is of a preview, and the offset of the one after it.
fn read_directory(layout: Layout, data: &[u8], offset: u64) -> Option<(bool, Option<u64>)> {
    // NewSubfileType, whose lowest bit marks a reduced copy
    const SUBFILE_TYPE: u64 = 254;
    let (count_size, entry_size, value_at, offset_size) = if layout.big {
        (8, 20, 12, 8)
    } else {
        (2, 12, 8, 4)
    };
    let count = layout.number(data, offset, count_size)?;
    let entries = offset.checked_add(count_size as u64)?;
    let end = entries.checked_add(count.checked_mul(entry_size)?)?;
    // Entries are in order of their tags, so this one comes first
    let is_preview = count > 0
        && layout.number(data, entries, 2)? == SUBFILE_TYPE
        && layout.number(data, entries + value_at, 4)? & 1 == 1;
    Some((is_preview, layout.number(data, end, offset_size)))
}

/// Makes the page whose directory is at `offset` the first of the file.
pub(super) fn show_page(data: &mut [u8], offset: u64) {
    let Some(layout) = Layout::of(data) else {
        return;
    };
    let (at, size) = layout.first_offset();
    let bytes = if layout.little_endian {
        offset.to_le_bytes()[..size].to_vec()
    } else {
        offset.to_be_bytes()[8 - size..].to_vec()
    };
    data[at..at + size].copy_from_slice(&bytes);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use image::{codecs::tiff::TiffEncoder, GrayImage, ImageEncoder, Luma};

    /// One-page TIFF files joined into one of several pages, each `size` pixels of one grey.
    pub(crate) fn joined(pages: &[Vec<u8>]) -> Vec<u8> {
        let mut all: Vec<u8> = Vec::new();
        let mut link = 0;
        for page in pages {
            let (base, mut page) = (all.len() as u64, page.clone());
            let layout = Layout::of(&page).unwrap();
            assert!(layout.little_endian && !layout.big, "test files only");
            let directory = layout.number(&page, 4, 4).unwrap();
            let count = layout.number(&page, directory, 2).unwrap();
            // Every offset in the page moves with it
            let shift = |page: &mut Vec<u8>, at: u64| {
                let moved = layout.number(page, at, 4).unwrap() + base;
                page[at as usize..at as usize + 4].copy_from_slice(&(moved as u32).to_le_bytes());
            };
            for entry in (0..count).map(|n| directory + 2 + n * 12) {
                let tag = layout.number(&page, entry, 2).unwrap();
                let kind = layout.number(&page, entry + 2, 2).unwrap();
                let items = layout.number(&page, entry + 4, 4).unwrap();
                let size = items * [0, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8][kind as usize];
                if size > 4 {
                    let list = layout.number(&page, entry + 8, 4).unwrap();
                    if tag == 273 {
                        (0..items).for_each(|n| shift(&mut page, list + n * 4));
                    }
                    shift(&mut page, entry + 8);
                } else if tag == 273 {
                    shift(&mut page, entry + 8);
                }
            }
            all.extend(&page);
            if base > 0 {
                let to = (base + directory) as u32;
                all[link..link + 4].copy_from_slice(&to.to_le_bytes());
            }
            link = (base + directory + 2 + count * 12) as usize;
        }
        all
    }

    fn grey(shade: u8) -> Vec<u8> {
        let picture = GrayImage::from_pixel(40, 30, Luma([shade]));
        let mut file = std::io::Cursor::new(Vec::new());
        TiffEncoder::new(&mut file)
            .write_image(&picture, 40, 30, image::ExtendedColorType::L8)
            .unwrap();
        file.into_inner()
    }

    fn first_shade(data: &[u8]) -> u8 {
        let picture = image::load_from_memory_with_format(data, image::ImageFormat::Tiff);
        picture.unwrap().to_luma8().get_pixel(5, 5)[0]
    }

    #[test]
    fn every_page_can_be_made_the_first() {
        let mut file = joined(&[grey(10), grey(20), grey(30)]);
        let pages = page_offsets(&file);
        assert_eq!(pages.len(), 3);
        for (offset, shade) in pages.into_iter().zip([10, 20, 30]) {
            show_page(&mut file, offset);
            assert_eq!(first_shade(&file), shade);
        }
    }

    #[test]
    fn other_and_damaged_files_have_no_pages_to_find() {
        assert!(page_offsets(b"").is_empty());
        assert!(page_offsets(b"\x89PNG\r\n").is_empty());
        assert!(page_offsets(b"II*\0\xff\xff\xff\xff").is_empty());
        // A directory that names itself as the next one
        let mut looped = b"II*\0\x08\0\0\0".to_vec();
        looped.extend(b"\0\0\x08\0\0\0");
        assert_eq!(page_offsets(&looped), [8]);
    }

    #[test]
    fn both_byte_orders_and_big_files_are_understood() {
        let big_endian = b"MM\0\x2a\0\0\0\x08\0\0\0\0\0\0";
        assert_eq!(page_offsets(big_endian), [8]);
        let mut big_tiff = b"II\x2b\0\x08\0\0\0\x10\0\0\0\0\0\0\0".to_vec();
        big_tiff.extend([0; 16]);
        assert_eq!(page_offsets(&big_tiff), [16]);
        show_page(&mut big_tiff, 0x0102);
        assert_eq!(big_tiff[8..16], [2, 1, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn previews_are_not_pages() {
        // One directory with one entry: NewSubfileType, LONG, 1 item, value 1
        let mut file = b"II*\0\x08\0\0\0\x01\0\xfe\0\x04\0\x01\0\0\0\x01\0\0\0\0\0\0\0".to_vec();
        assert!(page_offsets(&file).is_empty());
        file[18] = 2; // a page of several
        assert_eq!(page_offsets(&file), [8]);
    }
}
