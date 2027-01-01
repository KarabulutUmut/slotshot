use super::{Area, Bitmap, read_region};
use image::RgbaImage;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC, HGDIOBJ, ReleaseDC,
    SRCCOPY, SelectObject,
};

pub(super) fn capture(area: &Area) -> Result<RgbaImage, String> {
    let screen = Screen::get()?;
    read_region(Surface::new(&screen.0, area)?, area)
}

struct Screen(HDC);

impl Screen {
    fn get() -> Result<Self, String> {
        // SAFETY: A null window requests the entire screen. The synchronous
        // worker keeps the DC on this thread until Drop calls ReleaseDC.
        let dc = unsafe { GetDC(None) };
        if dc.is_invalid() {
            return Err("Could not access the Windows screen. Retry capture.".into());
        }
        Ok(Self(dc))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: This is the matching window and DC from GetDC above.
        unsafe { ReleaseDC(None, self.0) };
    }
}

struct Surface<'a> {
    source: &'a HDC,
    memory: HDC,
    bitmap: HBITMAP,
}

impl<'a> Surface<'a> {
    fn new(source: &'a HDC, area: &Area) -> Result<Self, String> {
        // SAFETY: The source lives through read_region. Use its color format
        // because a fresh memory DC starts with a monochrome bitmap.
        unsafe {
            let memory = CreateCompatibleDC(Some(*source));
            if memory.is_invalid() {
                return Err("Could not create a Windows capture context.".into());
            }
            let bitmap = CreateCompatibleBitmap(*source, area.width, area.height);
            if bitmap.is_invalid() {
                let _ = DeleteDC(memory);
                return Err("Could not create a Windows capture bitmap.".into());
            }
            Ok(Self {
                source,
                memory,
                bitmap,
            })
        }
    }
}

impl Bitmap for Surface<'_> {
    type Original = HGDIOBJ;

    fn select(&mut self) -> Option<HGDIOBJ> {
        // SAFETY: Both are live, compatible and private to this operation.
        let previous = unsafe { SelectObject(self.memory, self.bitmap.into()) };
        (!previous.is_invalid()).then_some(previous)
    }

    fn copy(&mut self, area: &Area) -> bool {
        // SAFETY: The selected bitmap has the validated physical dimensions.
        unsafe {
            BitBlt(
                self.memory,
                0,
                0,
                area.width,
                area.height,
                Some(*self.source),
                area.x,
                area.y,
                SRCCOPY,
            )
            .is_ok()
        }
    }

    fn restore(&mut self, original: HGDIOBJ) -> bool {
        // SAFETY: Re-select the borrowed original into its own memory DC.
        unsafe { SelectObject(self.memory, original) == self.bitmap.into() }
    }

    fn read(&mut self, pixels: &mut RgbaImage) -> i32 {
        let (width, height) = pixels.dimensions();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: The bitmap is no longer selected in any DC. Top-down BGRA
        // rows are DWORD-aligned even at odd widths and fit the checked buffer.
        unsafe {
            GetDIBits(
                self.memory,
                self.bitmap,
                0,
                height,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            )
        }
    }

    fn delete_dc(&mut self) -> bool {
        // SAFETY: Only the private DC from CreateCompatibleDC is destroyed.
        unsafe { DeleteDC(self.memory).as_bool() }
    }

    fn delete_bitmap(&mut self) -> bool {
        // SAFETY: read_region has detached the bitmap or destroyed its DC.
        unsafe { DeleteObject(self.bitmap.into()).as_bool() }
    }
}

#[cfg(test)]
#[test]
fn offscreen_odd_width_crop_matches_the_source_in_top_down_rgb_order() {
    use super::{Display, PixelRegion};
    use windows::Win32::{Foundation::COLORREF, Graphics::Gdi::SetPixelV};

    let display = Display {
        id: 1,
        x: 0,
        y: 0,
        width: 5,
        height: 4,
        scale: 1.0,
    };
    let area = |x, y, width, height| {
        Area::new(
            &display,
            PixelRegion {
                x,
                y,
                width,
                height,
            },
        )
        .unwrap()
    };
    // The screen determines the compatible color format only. BitBlt's only
    // source is a memory DC containing six distinct colors and a white border.
    let screen = Screen::get().unwrap();
    let mut source = Surface::new(&screen.0, &area(0, 0, 5, 4)).unwrap();
    let original = source.select().unwrap();
    let pattern = [
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [0, 255, 255],
        [255, 0, 255],
        [255, 255, 0],
    ];
    for y in 0..4 {
        for x in 0..5 {
            let [r, g, b] = if (1..=3).contains(&x) && (1..=2).contains(&y) {
                pattern[((y - 1) * 3 + x - 1) as usize]
            } else {
                [255; 3]
            };
            let color = COLORREF(u32::from_le_bytes([r, g, b, 0]));
            // SAFETY: All writes are within the private, selected 5 × 4 bitmap.
            assert!(unsafe { SetPixelV(source.memory, x, y, color) }.as_bool());
        }
    }
    let crop = area(1, 1, 3, 2);
    let image = read_region(Surface::new(&source.memory, &crop).unwrap(), &crop);
    assert!(source.restore(original));
    assert!(source.delete_dc());
    assert!(source.delete_bitmap());
    let image = image.unwrap();
    assert_eq!(image.dimensions(), (3, 2));
    // SetPixelV specifies RGB only. Alpha preservation is tested with known bytes.
    for (actual, expected) in image.pixels().zip(pattern) {
        assert_eq!(actual.0[..3], expected);
    }
}
