//! Windows monitor pixels only. XCap still supplies the verified display geometry.
use super::{Display, MAX_PIXELS};
use crate::region::PixelRegion;
use image::RgbaImage;

#[cfg(windows)]
mod gdi;

#[cfg(windows)]
pub(super) fn capture(display: &Display, region: PixelRegion) -> Result<RgbaImage, String> {
    gdi::capture(&Area::new(display, region)?)
}

struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    bytes: usize,
}

impl Area {
    fn new(display: &Display, region: PixelRegion) -> Result<Self, String> {
        const INVALID: &str = "Invalid Windows capture bounds. Retry capture.";
        // Check both exclusive edges before translating into the signed virtual desktop.
        let axis = |origin: i32, limit: u32, offset: u32, size: u32| {
            if size == 0 || offset.checked_add(size)? > limit {
                return None;
            }
            let start = origin.checked_add_unsigned(offset)?;
            start.checked_add_unsigned(size)?;
            Some((start, i32::try_from(size).ok()?))
        };
        let (x, width) = axis(display.x, display.width, region.x, region.width).ok_or(INVALID)?;
        let (y, height) =
            axis(display.y, display.height, region.y, region.height).ok_or(INVALID)?;
        let pixels = u64::from(region.width) * u64::from(region.height);
        if pixels > MAX_PIXELS {
            return Err("Selected region exceeds the 64 megapixel memory limit.".into());
        }
        let bytes = usize::try_from(pixels * 4).map_err(|_| INVALID)?;
        Ok(Self {
            x,
            y,
            width,
            height,
            bytes,
        })
    }
}

// One private memory DC and one compatible bitmap. The original selection
// is borrowed. This seam lets tests fail each step without a Windows desktop.
trait Bitmap {
    type Original;
    fn select(&mut self) -> Option<Self::Original>;
    fn copy(&mut self, area: &Area) -> bool;
    fn restore(&mut self, original: Self::Original) -> bool;
    fn read(&mut self, pixels: &mut RgbaImage) -> i32;
    fn delete_dc(&mut self) -> bool;
    fn delete_bitmap(&mut self) -> bool;
}

fn read_region(mut bitmap: impl Bitmap, area: &Area) -> Result<RgbaImage, String> {
    let mut restore_failed = false;
    let result = (|| -> Result<_, String> {
        let original = bitmap
            .select()
            .ok_or("Could not select the capture bitmap.")?;
        // Always restore, including on BitBlt failure. GetDIBits requires a detached bitmap.
        let copied = bitmap.copy(area);
        restore_failed = !bitmap.restore(original);
        if restore_failed {
            return Err("Could not restore the original Windows bitmap. Retry capture.".into());
        }
        if !copied {
            return Err("Could not copy the selected screen region. Retry capture.".into());
        }
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(area.bytes)
            .map_err(|_| "Not enough memory for this capture.")?;
        pixels.resize(area.bytes, 0);
        let mut image = RgbaImage::from_raw(area.width as u32, area.height as u32, pixels)
            .ok_or("Invalid capture buffer.")?;
        let rows = bitmap.read(&mut image);
        if rows != area.height {
            return Err(format!(
                "Windows read {rows} of {} capture rows. Retry capture.",
                area.height
            ));
        }
        Ok(image)
    })();

    // Destroy the sole selecting DC first. If restoration and DeleteDC both
    // failed, the bitmap may still be selected and must not be deleted.
    let dc_deleted = bitmap.delete_dc();
    let bitmap_deleted = (dc_deleted || !restore_failed) && bitmap.delete_bitmap();
    if !dc_deleted || !bitmap_deleted {
        return Err("Could not release Windows capture resources. Restart Slotshot.".into());
    }
    let mut image = result?;
    // Keep XCap's BGRA alpha byte on supported Windows versions.
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display() -> Display {
        Display {
            id: 1,
            x: -1920,
            y: -1080,
            width: 1920,
            height: 1080,
            scale: 1.5,
        }
    }

    fn region(x: u32, y: u32, width: u32, height: u32) -> PixelRegion {
        PixelRegion {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn physical_crop_keeps_negative_origins_and_the_last_pixel() {
        let area = Area::new(&display(), region(1917, 1078, 3, 2)).unwrap();
        assert_eq!(
            (area.x, area.y, area.width, area.height, area.bytes),
            (-3, -2, 3, 2, 24)
        );
        let first = Area::new(&display(), region(0, 0, 1, 1)).unwrap();
        assert_eq!((first.x, first.y, first.bytes), (-1920, -1080, 4));
    }

    #[test]
    fn rejects_empty_out_of_bounds_overflowing_and_oversized_crops() {
        for invalid in [
            region(0, 0, 0, 1),
            region(0, 0, 1, 0),
            region(1919, 0, 2, 1),
            region(0, 1079, 1, 2),
            region(u32::MAX, 0, 2, 1),
            region(0, u32::MAX, 1, 2),
        ] {
            assert!(Area::new(&display(), invalid).is_err());
        }
        let large = Display {
            width: u32::MAX,
            height: u32::MAX,
            ..display()
        };
        assert_eq!(
            Area::new(&large, region(0, 0, 8192, 8192)).unwrap().bytes,
            256 * 1024 * 1024
        );
        assert!(Area::new(&large, region(0, 0, 8193, 8192)).is_err());
        let far = Display {
            x: i32::MAX - 1,
            y: i32::MAX,
            ..display()
        };
        assert!(Area::new(&far, region(2, 0, 1, 1)).is_err());
        assert!(Area::new(&far, region(0, 0, 2, 1)).is_err());
        assert!(Area::new(&far, region(0, 0, 1, 1)).is_err());
    }

    #[derive(Default)]
    struct Fake {
        calls: Vec<&'static str>,
        fail: &'static [&'static str],
        rows: i32,
    }

    impl Fake {
        fn call(&mut self, step: &'static str) -> bool {
            self.calls.push(step);
            !self.fail.contains(&step)
        }
    }

    impl Bitmap for &mut Fake {
        type Original = u8;
        fn select(&mut self) -> Option<u8> {
            self.call("select").then_some(42)
        }
        fn copy(&mut self, _: &Area) -> bool {
            self.call("copy")
        }
        fn restore(&mut self, original: u8) -> bool {
            assert_eq!(original, 42);
            self.call("restore")
        }
        fn read(&mut self, pixels: &mut RgbaImage) -> i32 {
            self.call("read");
            pixels
                .as_mut()
                .copy_from_slice(&[30, 20, 10, 0, 60, 50, 40, 128]);
            self.rows
        }
        fn delete_dc(&mut self) -> bool {
            self.call("dc")
        }
        fn delete_bitmap(&mut self) -> bool {
            self.call("bitmap")
        }
    }

    #[test]
    fn failures_restore_before_cleanup_and_never_read_a_selected_bitmap() {
        let area = Area::new(&display(), region(0, 0, 1, 2)).unwrap();
        let complete = &["select", "copy", "restore", "read", "dc", "bitmap"][..];
        for (fail, expected) in [
            (&["select"][..], &["select", "dc", "bitmap"][..]),
            (&["copy"], &["select", "copy", "restore", "dc", "bitmap"]),
            (&["restore"], &["select", "copy", "restore", "dc", "bitmap"]),
            (&["restore", "dc"], &["select", "copy", "restore", "dc"]),
            (&["dc"], complete),
            (&["bitmap"], complete),
        ] {
            let mut bitmap = Fake {
                fail,
                rows: 2,
                ..Default::default()
            };
            assert!(read_region(&mut bitmap, &area).is_err());
            assert_eq!(bitmap.calls, expected);
        }
    }

    #[test]
    fn only_a_full_read_returns_pixels_and_a_retry_preserves_alpha() {
        let area = Area::new(&display(), region(0, 0, 1, 2)).unwrap();
        let mut bitmap = Fake::default();
        for rows in [0, 1, -1, 3, 2] {
            bitmap.calls.clear();
            bitmap.rows = rows;
            let result = read_region(&mut bitmap, &area);
            assert_eq!(
                bitmap.calls,
                ["select", "copy", "restore", "read", "dc", "bitmap"]
            );
            if rows == 2 {
                assert_eq!(result.unwrap().as_raw(), &[10, 20, 30, 0, 40, 50, 60, 128]);
            } else {
                assert!(result.unwrap_err().contains("of 2 capture rows"));
            }
        }
    }
}
