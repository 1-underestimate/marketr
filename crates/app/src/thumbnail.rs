//! Thumbnails for the Asset Library: a picture decoded off the UI thread,
//! cut to a centred square and shrunk to the size its tile needs, and the
//! cache that keeps the ones shown last within a memory budget.
//!
//! A full-size photo is never kept: only the small square is. Pictures are
//! asked for by the tiles that are drawn, so what is scrolled past is not
//! decoded; a request not asked for again within a few frames is dropped
//! before it starts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gpui_kit::SvgRenderer;
use image::{DynamicImage, ImageDecoder as _, ImageReader, RgbaImage};

/// Decoded thumbnails kept, in bytes; the ones shown longest ago go first.
pub const BUDGET_BYTES: usize = 64 * 1024 * 1024;
/// A picture bigger than this on disk gets its kind's icon instead.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// A picture whose pixels would take more than this once decoded gets its
/// kind's icon too (about 85 megapixels in RGB). A file's header can claim
/// far more pixels than the file holds, and only some of the decoders keep
/// to the `image` crate's own allocation limit.
pub const MAX_DECODED_BYTES: u64 = 256 * 1024 * 1024;
/// Thumbnails decoded at the same time.
pub const DECODES_AT_ONCE: usize = 2;
/// A waiting thumbnail no tile asked for in this many frames is dropped.
pub const STALE_FRAMES: u64 = 4;

/// One thumbnail: a file as it was when it changed last, at a size.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    /// Side of the square in device pixels.
    pub px: u32,
}

/// Where a thumbnail is.
#[derive(Debug, PartialEq, Eq)]
pub enum ThumbState<'a, I> {
    /// Not asked for, waiting, or being decoded.
    Pending,
    Ready(&'a I),
    /// It cannot be decoded: its tile shows the kind's icon.
    Failed,
}

enum Slot<I> {
    Waiting { asked: u64 },
    Decoding,
    Ready { image: I, bytes: usize, shown: u64 },
    Failed,
}

/// The thumbnails decoded and waiting. Generic over the image so it is
/// tested without a window.
pub struct ThumbCache<I> {
    slots: HashMap<ThumbKey, Slot<I>>,
    /// Asked for and not started, in the order asked.
    waiting: Vec<ThumbKey>,
    /// Counts the frames drawn, for what was shown last and what is stale.
    frame: u64,
    bytes: usize,
    decoding: usize,
}

impl<I> Default for ThumbCache<I> {
    fn default() -> Self {
        Self {
            slots: HashMap::new(),
            waiting: Vec::new(),
            frame: 0,
            bytes: 0,
            decoding: 0,
        }
    }
}

impl<I: Clone> ThumbCache<I> {
    /// A new frame is being drawn.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    pub fn state(&self, key: &ThumbKey) -> ThumbState<'_, I> {
        match self.slots.get(key) {
            Some(Slot::Ready { image, .. }) => ThumbState::Ready(image),
            Some(Slot::Failed) => ThumbState::Failed,
            _ => ThumbState::Pending,
        }
    }

    /// A tile showing `key` is drawn: it counts as shown now, and is put in
    /// line to decode if it is new.
    pub fn want(&mut self, key: &ThumbKey) {
        let frame = self.frame;
        match self.slots.get_mut(key) {
            Some(Slot::Ready { shown, .. }) => *shown = frame,
            Some(Slot::Waiting { asked }) => *asked = frame,
            Some(Slot::Decoding | Slot::Failed) => {}
            None => {
                self.slots.insert(key.clone(), Slot::Waiting { asked: frame });
                self.waiting.push(key.clone());
            }
        }
    }

    /// The next thumbnail to decode, if fewer than `DECODES_AT_ONCE` are
    /// being decoded: of those asked for in the latest frame, the first
    /// asked. Waiting ones gone stale are dropped on the way.
    pub fn next_job(&mut self) -> Option<ThumbKey> {
        if self.decoding >= DECODES_AT_ONCE {
            return None;
        }
        let frame = self.frame;
        let slots = &mut self.slots;
        self.waiting.retain(|key| match slots.get(key) {
            Some(Slot::Waiting { asked }) if frame.saturating_sub(*asked) <= STALE_FRAMES => true,
            Some(Slot::Waiting { .. }) => {
                slots.remove(key);
                false
            }
            _ => false,
        });
        let asked = |key: &ThumbKey| match self.slots.get(key) {
            Some(Slot::Waiting { asked }) => *asked,
            _ => 0,
        };
        let latest = self.waiting.iter().map(asked).max()?;
        let at = self.waiting.iter().position(|key| asked(key) == latest)?;
        let key = self.waiting.remove(at);
        self.slots.insert(key.clone(), Slot::Decoding);
        self.decoding += 1;
        Some(key)
    }

    /// A decode ended: `image` and its size in bytes, or `None` when it
    /// failed. One for a key dropped meanwhile is let go.
    pub fn finished(&mut self, key: &ThumbKey, image: Option<(I, usize)>) {
        self.decoding = self.decoding.saturating_sub(1);
        if !matches!(self.slots.get(key), Some(Slot::Decoding)) {
            return;
        }
        let slot = match image {
            Some((image, bytes)) => {
                self.bytes += bytes;
                Slot::Ready {
                    image,
                    bytes,
                    shown: self.frame,
                }
            }
            None => Slot::Failed,
        };
        self.slots.insert(key.clone(), slot);
    }

    /// Lets go of the thumbnails shown longest ago until the rest fit in
    /// `budget` bytes; the ones shown in this frame stay. Returns the
    /// images let go, for the window to drop.
    pub fn evict(&mut self, budget: usize) -> Vec<I> {
        if self.bytes <= budget {
            return Vec::new();
        }
        let mut ready: Vec<(u64, ThumbKey)> = self
            .slots
            .iter()
            .filter_map(|(key, slot)| match slot {
                Slot::Ready { shown, .. } if *shown < self.frame => Some((*shown, key.clone())),
                _ => None,
            })
            .collect();
        ready.sort_by_key(|(shown, _)| *shown);
        let mut gone = Vec::new();
        for (_, key) in ready {
            if self.bytes <= budget {
                break;
            }
            if let Some(Slot::Ready { image, bytes, .. }) = self.slots.remove(&key) {
                self.bytes -= bytes;
                gone.push(image);
            }
        }
        gone
    }

    /// Forgets everything (another folder). Decodes still running end in
    /// `finished` and are let go. Returns the images, for the window to
    /// drop.
    pub fn clear(&mut self) -> Vec<I> {
        self.waiting.clear();
        self.bytes = 0;
        self.slots
            .drain()
            .filter_map(|(_, slot)| match slot {
                Slot::Ready { image, .. } => Some(image),
                _ => None,
            })
            .collect()
    }

    /// Bytes of the thumbnails kept.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

/// Whether the file is drawn by the SVG renderer rather than decoded.
fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

/// The picture at `path`, read whole within the limits above: an SVG drawn
/// `svg_width` wide, already in BGRA (`true`); any other picture decoded
/// and turned upright, in RGBA (`false`). A file too large, or a header
/// that claims too many pixels, is refused before anything is decoded.
fn read_picture(path: &Path, svg_width: u32, svg: &SvgRenderer) -> Result<(DynamicImage, bool), String> {
    let size = std::fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > MAX_FILE_BYTES {
        return Err("too large to decode".into());
    }
    if is_svg(path) {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let parsed = svg.parse_svg(&bytes).map_err(|error| error.to_string())?;
        let side = gpui_kit::DevicePixels(svg_width.max(1) as i32);
        let drawn = svg
            .render_parsed(&parsed, gpui_kit::SvgSize::Size(gpui_kit::size(side, side)))
            .map_err(|error| error.to_string())?;
        let found = drawn.size(0);
        let (width, height) = (i32::from(found.width) as u32, i32::from(found.height) as u32);
        let bgra = drawn.as_bytes(0).ok_or("the drawing is empty")?.to_vec();
        let buffer = RgbaImage::from_raw(width, height, bgra).ok_or("the drawing is malformed")?;
        return Ok((DynamicImage::ImageRgba8(buffer), true));
    }
    let reader = ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|error| error.to_string())?;
    if decoder.total_bytes() > MAX_DECODED_BYTES {
        return Err("too many pixels to decode".into());
    }
    let orientation = decoder.orientation().map_err(|error| error.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())?;
    image.apply_orientation(orientation);
    Ok((image, false))
}

/// RGBA to the BGRA GPUI draws.
fn to_bgra(image: &mut RgbaImage) {
    for pixel in image.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
}

/// The thumbnail of the picture at `path`: a centred square at most `px`
/// on a side, in BGRA as GPUI draws it. A turned photo is turned upright.
/// Touches the disk and works the CPU: run it off the UI thread.
pub fn decode(path: &Path, px: u32, svg: &SvgRenderer) -> Result<RgbaImage, String> {
    // An SVG as wide as the thumbnail.
    let (image, bgra) = read_picture(path, px, svg)?;
    let mut thumb = square(image, px).into_rgba8();
    if !bgra {
        to_bgra(&mut thumb);
    }
    Ok(thumb)
}

/// The picture at `path` whole, as a board shows it: its longer side at
/// most `max_side` (an SVG is drawn that wide), upright, in BGRA as GPUI
/// draws it. The limits are a thumbnail's: a board's images are read on
/// their own path, and GPUI's own loader reads and decodes any file whole,
/// whatever its header claims. Touches the disk and works the CPU: run it
/// off the UI thread.
pub fn decode_whole(path: &Path, max_side: u32, svg: &SvgRenderer) -> Result<RgbaImage, String> {
    let max_side = max_side.max(1);
    let (image, bgra) = read_picture(path, max_side, svg)?;
    let image = match image.width().max(image.height()) > max_side {
        true => image.thumbnail(max_side, max_side),
        false => image,
    };
    let mut whole = image.into_rgba8();
    if !bgra {
        to_bgra(&mut whole);
    }
    Ok(whole)
}

/// The centred square of `image`, shrunk to `px` on a side if it is
/// bigger. A smaller one is not blown up: the tile scales it.
pub fn square(image: DynamicImage, px: u32) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    let side = width.min(height);
    let cropped = if width == height {
        image
    } else {
        image.crop_imm((width - side) / 2, (height - side) / 2, side, side)
    };
    if side > px {
        cropped.thumbnail(px, px)
    } else {
        cropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn key(name: &str) -> ThumbKey {
        ThumbKey {
            path: PathBuf::from(name),
            modified: None,
            px: 100,
        }
    }

    #[test]
    fn decodes_what_is_shown_newest_first_two_at_a_time() {
        let mut cache: ThumbCache<&str> = ThumbCache::default();
        cache.next_frame();
        for name in ["a", "b", "c"] {
            cache.want(&key(name));
        }
        assert_eq!(cache.state(&key("a")), ThumbState::Pending);
        assert_eq!(cache.next_job(), Some(key("a")));
        assert_eq!(cache.next_job(), Some(key("b")));
        // Two at a time.
        assert_eq!(cache.next_job(), None);
        cache.finished(&key("a"), Some(("A", 10)));
        assert_eq!(cache.state(&key("a")), ThumbState::Ready(&"A"));
        assert_eq!(cache.bytes(), 10);

        // Scrolled on: d is asked for in a later frame and goes before c.
        cache.next_frame();
        cache.want(&key("d"));
        assert_eq!(cache.next_job(), Some(key("d")));
        cache.finished(&key("b"), None);
        assert_eq!(cache.state(&key("b")), ThumbState::Failed);
        // A failed one is not asked again.
        cache.want(&key("b"));
        assert_eq!(cache.next_job(), Some(key("c")));
    }

    #[test]
    fn what_was_scrolled_past_is_not_decoded() {
        let mut cache: ThumbCache<&str> = ThumbCache::default();
        cache.next_frame();
        cache.want(&key("busy1"));
        cache.want(&key("busy2"));
        cache.want(&key("past"));
        assert!(cache.next_job().is_some() && cache.next_job().is_some());
        for _ in 0..=STALE_FRAMES {
            cache.next_frame();
        }
        cache.finished(&key("busy1"), Some(("1", 1)));
        // "past" was not asked for since: dropped, not decoded.
        assert_eq!(cache.next_job(), None);
        assert_eq!(cache.state(&key("past")), ThumbState::Pending);
        // Shown again later, it is asked for afresh.
        cache.want(&key("past"));
        assert_eq!(cache.next_job(), Some(key("past")));
    }

    #[test]
    fn the_budget_lets_go_of_what_was_shown_longest_ago() {
        let mut cache: ThumbCache<&str> = ThumbCache::default();
        for name in ["old", "mid", "new"] {
            cache.next_frame();
            cache.want(&key(name));
            let job = cache.next_job().unwrap();
            cache.finished(&job, Some((name, 40)));
        }
        assert_eq!(cache.bytes(), 120);
        // "mid" is shown again in this frame; "new" was shown a frame ago.
        cache.next_frame();
        cache.want(&key("mid"));
        assert_eq!(cache.evict(200), Vec::<&str>::new());
        assert_eq!(cache.evict(50), vec!["old", "new"]);
        assert_eq!(cache.bytes(), 40);
        assert_eq!(cache.state(&key("old")), ThumbState::Pending);
        assert_eq!(cache.state(&key("mid")), ThumbState::Ready(&"mid"));
        // What is in view stays even over the budget.
        assert_eq!(cache.evict(0), Vec::<&str>::new());
    }

    #[test]
    fn another_folder_starts_empty_and_late_results_are_dropped() {
        let mut cache: ThumbCache<&str> = ThumbCache::default();
        cache.next_frame();
        cache.want(&key("done"));
        let job = cache.next_job().unwrap();
        cache.finished(&job, Some(("D", 5)));
        cache.want(&key("running"));
        let running = cache.next_job().unwrap();
        assert_eq!(cache.clear(), vec!["D"]);
        assert_eq!(cache.bytes(), 0);
        cache.finished(&running, Some(("late", 5)));
        assert_eq!(cache.state(&running), ThumbState::Pending);
        assert_eq!(cache.bytes(), 0);
        // Its decoding slot is free again.
        cache.want(&key("x"));
        cache.want(&key("y"));
        assert!(cache.next_job().is_some() && cache.next_job().is_some());
    }

    fn svg_renderer() -> SvgRenderer {
        SvgRenderer::new(Arc::new(crate::assets::Assets))
    }

    #[test]
    fn a_photo_becomes_a_small_upright_square() {
        let dir = tempfile::tempdir().unwrap();
        // Wide and red on the left half, blue on the right.
        let mut wide = RgbaImage::new(400, 200);
        for (x, _, pixel) in wide.enumerate_pixels_mut() {
            *pixel = if x < 200 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            };
        }
        let path = dir.path().join("wide.png");
        wide.save(&path).unwrap();
        let thumb = decode(&path, 50, &svg_renderer()).unwrap();
        assert_eq!(thumb.dimensions(), (50, 50));
        // The centre square: red on its left, blue on its right, in BGRA.
        assert_eq!(thumb.get_pixel(5, 25).0, [0, 0, 255, 255]);
        assert_eq!(thumb.get_pixel(45, 25).0, [255, 0, 0, 255]);

        // A small picture is not blown up.
        let small = dir.path().join("small.png");
        RgbaImage::new(20, 30).save(&small).unwrap();
        assert_eq!(decode(&small, 50, &svg_renderer()).unwrap().dimensions(), (20, 20));
    }

    #[test]
    fn a_drawing_is_drawn_and_a_broken_file_fails() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("logo.svg");
        std::fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20"><rect width="10" height="20" fill="red"/></svg>"#,
        )
        .unwrap();
        let thumb = decode(&svg, 64, &svg_renderer()).unwrap();
        assert_eq!(thumb.dimensions(), (64, 64));
        // Red in BGRA.
        assert_eq!(thumb.get_pixel(32, 32).0, [0, 0, 255, 255]);

        let broken = dir.path().join("broken.jpg");
        std::fs::write(&broken, b"not a picture").unwrap();
        assert!(decode(&broken, 64, &svg_renderer()).is_err());
        assert!(decode(&dir.path().join("missing.png"), 64, &svg_renderer()).is_err());
    }

    #[test]
    fn a_header_that_claims_huge_pixels_is_not_decoded() {
        // A 58-byte BMP whose header says 60000 x 60000 at 24 bits: about
        // 10 GB once decoded. It must fail before anything is allocated.
        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&58u32.to_le_bytes()); // file size
        bmp.extend_from_slice(&0u32.to_le_bytes()); // reserved
        bmp.extend_from_slice(&54u32.to_le_bytes()); // where the pixels start
        bmp.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
        bmp.extend_from_slice(&60_000i32.to_le_bytes()); // width
        bmp.extend_from_slice(&60_000i32.to_le_bytes()); // height
        bmp.extend_from_slice(&1u16.to_le_bytes()); // planes
        bmp.extend_from_slice(&24u16.to_le_bytes()); // bits per pixel
        bmp.extend_from_slice(&[0; 24]); // no compression, sizes, colours
        bmp.extend_from_slice(&[0; 4]); // one pixel and padding
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.bmp");
        std::fs::write(&path, &bmp).unwrap();
        let error = decode(&path, 64, &svg_renderer()).unwrap_err();
        assert_eq!(error, "too many pixels to decode");
        // A board reads its images with the same limits.
        let error = decode_whole(&path, 2048, &svg_renderer()).unwrap_err();
        assert_eq!(error, "too many pixels to decode");
    }

    #[test]
    fn a_board_reads_a_picture_whole_and_no_bigger_than_it_needs() {
        let dir = tempfile::tempdir().unwrap();
        // Wide, red on the left half and blue on the right.
        let mut wide = RgbaImage::new(400, 100);
        for (x, _, pixel) in wide.enumerate_pixels_mut() {
            *pixel = if x < 200 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            };
        }
        let path = dir.path().join("wide.png");
        wide.save(&path).unwrap();
        // Whole, not cut to a square, in BGRA.
        let whole = decode_whole(&path, 1000, &svg_renderer()).unwrap();
        assert_eq!(whole.dimensions(), (400, 100));
        assert_eq!(whole.get_pixel(10, 50).0, [0, 0, 255, 255]);
        assert_eq!(whole.get_pixel(390, 50).0, [255, 0, 0, 255]);
        // Shrunk to the longest side it may have, its proportions kept.
        assert_eq!(decode_whole(&path, 100, &svg_renderer()).unwrap().dimensions(), (100, 25));

        // A drawing is drawn as wide as that, at its own proportions.
        let svg = dir.path().join("tall.svg");
        std::fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20"><rect width="10" height="20" fill="red"/></svg>"#,
        )
        .unwrap();
        let drawn = decode_whole(&svg, 64, &svg_renderer()).unwrap();
        assert_eq!(drawn.dimensions(), (32, 64));
        assert_eq!(drawn.get_pixel(16, 32).0, [0, 0, 255, 255]);

        let broken = dir.path().join("broken.png");
        std::fs::write(&broken, b"not a picture").unwrap();
        assert!(decode_whole(&broken, 64, &svg_renderer()).is_err());
        assert!(decode_whole(&dir.path().join("missing.png"), 64, &svg_renderer()).is_err());
    }
}
