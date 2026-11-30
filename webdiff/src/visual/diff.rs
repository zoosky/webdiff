//! The comparison of two screenshots, pixel by pixel (f0012).

use std::io::Cursor;

use image::{ImageFormat, Rgba, RgbaImage};

use crate::Error;

/// The default tolerance of [`compare`]: the largest difference of a color
/// channel, from 0 to 255, that does not count. Anti-aliasing and font
/// smoothing change the edges of text and shapes by a few steps.
pub const DEFAULT_TOLERANCE: u8 = 24;

/// The color of a different pixel in the diff image: red.
const MARK: Rgba<u8> = Rgba([220, 38, 38, 255]);

/// The comparison of two screenshots ([`compare`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diff {
    /// The width of the diff image: the larger width of the two screenshots.
    pub width: u32,
    /// The height of the diff image: the larger height. A full-page
    /// screenshot of a longer page is higher.
    pub height: u32,
    /// The number of different pixels. A pixel that only one screenshot has
    /// is different too.
    pub different: u64,
    /// The diff image as PNG: the new screenshot in light gray, with each
    /// different pixel in red.
    pub image: Vec<u8>,
}

impl Diff {
    /// The number of pixels of the diff image.
    pub fn total(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// The share of the different pixels, from 0 to 1.
    pub fn share(&self) -> f64 {
        match self.total() {
            0 => 0.0,
            // The counts of a screenshot stay far below 2^52, so the
            // conversion keeps them exactly.
            #[allow(clippy::cast_precision_loss)]
            total => self.different as f64 / total as f64,
        }
    }
}

/// Compares the PNG screenshots `old` and `new`, pixel by pixel. A pixel is
/// different when a color channel differs by more than `tolerance`, from 0
/// to 255 (see [`DEFAULT_TOLERANCE`]).
///
/// # Example
///
/// ```
/// use webdiff::visual::{DEFAULT_TOLERANCE, compare};
///
/// let white = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 255, 255, 255]));
/// let mut png = Vec::new();
/// white
///     .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
///     .unwrap();
/// let diff = compare(&png, &png, DEFAULT_TOLERANCE).unwrap();
/// assert_eq!(diff.different, 0);
/// ```
///
/// # Errors
///
/// Returns [`Error::Visual`] when a screenshot is not a PNG image, or when
/// the diff image cannot be written.
pub fn compare(old: &[u8], new: &[u8], tolerance: u8) -> Result<Diff, Error> {
    let read = |bytes: &[u8], which: &str| {
        image::load_from_memory_with_format(bytes, ImageFormat::Png)
            .map(|image| image.to_rgba8())
            .map_err(|error| Error::Visual {
                reason: format!("the {which} screenshot is not a PNG image: {error}"),
            })
    };
    let (old, new) = (read(old, "old")?, read(new, "new")?);
    let (width, height) = (old.width().max(new.width()), old.height().max(new.height()));
    let pixel = |image: &RgbaImage, x: u32, y: u32| {
        (x < image.width() && y < image.height()).then(|| *image.get_pixel(x, y))
    };
    let mut out = RgbaImage::new(width, height);
    let mut different = 0;
    for y in 0..height {
        for x in 0..width {
            let (a, b) = (pixel(&old, x, y), pixel(&new, x, y));
            let same = match (a, b) {
                (Some(a), Some(b)) => {
                    a.0.iter()
                        .zip(b.0.iter())
                        .all(|(a, b)| a.abs_diff(*b) <= tolerance)
                }
                _ => false,
            };
            if same {
                out.put_pixel(x, y, light(b.or(a).unwrap_or(MARK)));
            } else {
                different += 1;
                out.put_pixel(x, y, MARK);
            }
        }
    }
    let mut image = Vec::new();
    out.write_to(&mut Cursor::new(&mut image), ImageFormat::Png)
        .map_err(|error| Error::Visual {
            reason: format!("the diff image cannot be written: {error}"),
        })?;
    Ok(Diff {
        width,
        height,
        different,
        image,
    })
}

/// `pixel` as a light gray, so the red marks are easy to see.
fn light(pixel: Rgba<u8>) -> Rgba<u8> {
    let [r, g, b, _] = pixel.0;
    let luma = (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b)) / 1000;
    // From 192 for black to 255 for white.
    let value = u8::try_from(255 - (255 - luma) / 4).unwrap_or(u8::MAX);
    Rgba([value, value, value, 255])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG of `width` × `height` white pixels, with the rectangle `rect`
    /// (x, y, width, height) in `color`.
    fn png(width: u32, height: u32, rect: Option<(u32, u32, u32, u32)>, color: [u8; 4]) -> Vec<u8> {
        let mut image = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]));
        if let Some((x0, y0, w, h)) = rect {
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    image.put_pixel(x, y, Rgba(color));
                }
            }
        }
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn a_changed_rectangle_is_marked_and_nothing_else() {
        let old = png(40, 30, Some((10, 5, 8, 6)), [0, 0, 255, 255]);
        let new = png(40, 30, Some((10, 5, 8, 6)), [0, 160, 0, 255]);

        let diff = compare(&old, &new, DEFAULT_TOLERANCE).unwrap();

        assert_eq!((diff.width, diff.height), (40, 30));
        assert_eq!(diff.different, 8 * 6);
        assert!((diff.share() - 48.0 / 1200.0).abs() < 1e-9);
        let image = image::load_from_memory(&diff.image).unwrap().to_rgba8();
        for (x, y, pixel) in image.enumerate_pixels() {
            let inside = (10..18).contains(&x) && (5..11).contains(&y);
            assert_eq!(*pixel == MARK, inside, "{x},{y}");
        }
    }

    #[test]
    fn a_small_difference_is_in_the_tolerance() {
        let old = png(10, 10, Some((0, 0, 10, 10)), [100, 100, 100, 255]);
        let new = png(10, 10, Some((0, 0, 10, 10)), [110, 95, 100, 255]);

        assert_eq!(compare(&old, &new, DEFAULT_TOLERANCE).unwrap().different, 0);
        assert_eq!(compare(&old, &new, 0).unwrap().different, 100);
    }

    #[test]
    fn the_part_of_a_longer_page_is_different() {
        let old = png(10, 10, None, [0, 0, 0, 255]);
        let new = png(10, 14, None, [0, 0, 0, 255]);

        let diff = compare(&old, &new, DEFAULT_TOLERANCE).unwrap();

        assert_eq!((diff.width, diff.height, diff.different), (10, 14, 40));
    }

    #[test]
    fn a_file_that_is_not_png_is_an_error() {
        let png = png(2, 2, None, [0, 0, 0, 255]);
        let error = compare(b"not an image", &png, DEFAULT_TOLERANCE).unwrap_err();
        assert!(
            error.to_string().contains("old screenshot is not a PNG"),
            "{error}"
        );
    }
}
