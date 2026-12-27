//! Optional contact lighting for the liquid style. A one-device-pixel
//! erosion of the final silhouette gives the inner edge, including the
//! moving neck. This uses no desktop pixels and never widens the hit area.

#[derive(Clone, Copy, Debug)]
pub(crate) struct Light {
    pub bottom: u32,
    pub upper: u32,
    pub lower: u32,
}

impl Light {
    pub fn new(bottom: u32, hover: bool) -> Self {
        Self {
            bottom: bottom.max(1),
            upper: if hover { 53 } else { 42 },
            lower: if hover { 25 } else { 17 },
        }
    }

    pub fn paint(self, image: &mut tiny_skia::Pixmap) {
        let w = image.width() as usize;
        let h = (image.height().min(self.bottom)) as usize;
        let data = image.data_mut();
        for y in 0..h {
            let strength =
                (self.upper * (self.bottom - y as u32) + self.lower * y as u32 + self.bottom / 2)
                    / self.bottom;
            for x in 0..w {
                let i = (y * w + x) * 4;
                let a = data[i + 3];
                if a == 0 {
                    continue;
                }
                // The top edge of a notch terminates at the monitor bezel.
                let up = if y > 0 { data[i + 3 - w * 4] } else { a };
                let side = if x == 0 || x + 1 == w {
                    0
                } else {
                    data[i - 1].min(data[i + 7])
                };
                let down = if y + 1 < h { data[i + 3 + w * 4] } else { 0 };
                let edge = u32::from(a.saturating_sub(up.min(side).min(down)));
                if edge == 0 {
                    continue;
                }
                let mix = (strength * edge + 127) / 255;
                for v in &mut data[i..i + 3] {
                    let room = u32::from(a.saturating_sub(*v));
                    *v += ((room * mix + 127) / 255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_only_uses_existing_alpha_and_keeps_the_top_bezel_open() {
        let mut img = tiny_skia::Pixmap::new(9, 9).unwrap();
        for y in 0..7 {
            for x in 1..8 {
                img.data_mut()[(y * 9 + x) * 4 + 3] = if x == 1 { 128 } else { 255 };
            }
        }
        let before = img.clone();
        Light::new(9, false).paint(&mut img);
        for (a, b) in img.pixels().iter().zip(before.pixels()) {
            assert_eq!(a.alpha(), b.alpha());
            assert!(a.red() <= a.alpha());
        }
        assert_eq!(img.pixel(5, 0).unwrap().red(), 0);
        assert_eq!(img.pixel(5, 3).unwrap().red(), 0);
        assert!(img.pixel(7, 0).unwrap().red() > img.pixel(7, 6).unwrap().red());
        assert!(img.pixel(5, 6).unwrap().red() > 0);
    }
}
