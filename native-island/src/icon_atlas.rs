//! Static, transparent variants of the project's Lucide SVGs. The source
//! paths remain authoritative for animation, new colors and unlisted sizes.
//! See scripts/generate-native-icons.mjs and LUCIDE-LICENSE.
use std::{collections::HashMap, sync::OnceLock};
use tiny_skia::{IntRect, Pixmap};

struct Asset {
    quarter_stroke: u8,
    color: u32,
    size: u32,
    layers: Vec<Pixmap>,
}

type Atlas = HashMap<String, Vec<Asset>>;
type Entry = (String, u32, u32, u8, Vec<[i32; 2]>);

/// An isolated 20-DIP Lucide mark with an ordered gradient. Device origin
/// is relative to the painting surface, including nested offscreen layers.
pub fn lab_mark(x: i32, y: i32) -> Option<&'static Pixmap> {
    static MARKS: OnceLock<Option<Vec<Pixmap>>> = OnceLock::new();
    MARKS
        .get_or_init(|| {
            let sheet = Pixmap::decode_png(include_bytes!("../assets/lab-mark.png")).ok()?;
            (0..64)
                .map(|i| sheet.clone_rect(IntRect::from_xywh(20 * (i % 8), 20 * (i / 8), 20, 20)?))
                .collect()
        })
        .as_ref()?
        .get((y.rem_euclid(8) * 8 + x.rem_euclid(8)) as usize)
}

/// The reference rasterizer keeps the first small path written into a
/// 1/256-pixel translation cell. Direct mounts do not visit the near-zero
/// translation on the last step of an entrance.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum IconPhase {
    #[default]
    Direct,
    Vertical,
    Panel,
}

impl IconPhase {
    fn translated(name: &str, size: u32, stroke: u8, color: u32) -> Option<&'static Pixmap> {
        static SYMBOLS: OnceLock<Option<Atlas>> = OnceLock::new();
        SYMBOLS
            .get_or_init(|| {
                decode_sheet(
                    include_bytes!("../assets/settled.png"),
                    include_str!("../assets/settled.json"),
                )
            })
            .as_ref()?
            .get(name)?
            .iter()
            .find(|a| a.size == size && a.color == color && a.quarter_stroke == stroke)?
            .layers
            .first()
    }

    pub fn mark(self, name: &str, size: u32, color: u32) -> Option<&'static Pixmap> {
        if matches!((self, size), (Self::Vertical, 44) | (Self::Panel, 52)) {
            if let Some(translated) = Self::translated(name, size, 7, color) {
                return Some(translated);
            }
        }
        source_mark(name, size, color)
    }

    pub fn glyph(
        self,
        name: &str,
        size: u32,
        stroke: f64,
        color: u32,
    ) -> Option<&'static [Pixmap]> {
        if self == Self::Panel && size == 20 && stroke == 1.75 {
            if let Some(symbol) = Self::translated(name, size, 7, color) {
                return Some(std::slice::from_ref(symbol));
            }
        }
        lookup(name, size, stroke, color)
    }

    pub fn ring(self, kind: Ring, size: u32, color: u32, fraction: f64) -> Option<&'static Pixmap> {
        // Updating the dash offset repaints the path even if the measured
        // arc is still long enough to close. Never reuse its former coverage.
        let name = match self {
            Self::Vertical => "timer-scroll",
            Self::Panel => "timer-panel",
            Self::Direct => return kind.closed_icon(size, color),
        };
        if matches!(kind, Ring::Timer) && size == 52 && fraction == 1. {
            if let Some(icon) = Self::translated(name, size, 10, color) {
                return Some(icon);
            }
        }
        kind.closed_icon(size, color)
    }
}

#[derive(Clone, Copy)]
pub enum Ring {
    Timer,
    Countdown,
}

impl Ring {
    pub fn closed_icon(self, size: u32, color: u32) -> Option<&'static Pixmap> {
        static SMALL: OnceLock<Option<Pixmap>> = OnceLock::new();
        static LARGE: OnceLock<Option<Pixmap>> = OnceLock::new();
        static CLOCK: OnceLock<Option<Pixmap>> = OnceLock::new();
        static WARNING: OnceLock<Option<Pixmap>> = OnceLock::new();
        let (cache, bytes): (_, &[u8]) = match (self, size, color) {
            (Self::Timer, 24, 0xff9f0aff) => {
                (&SMALL, include_bytes!("../assets/timer-ring-24.png"))
            }
            (Self::Timer, 52, 0xff9f0aff) => {
                (&LARGE, include_bytes!("../assets/timer-ring-52.png"))
            }
            (Self::Countdown, 36, 0xffffffff) => {
                (&CLOCK, include_bytes!("../assets/countdown-ring-36.png"))
            }
            (Self::Countdown, 36, 0xff9f0aff) => {
                (&WARNING, include_bytes!("../assets/warning-ring-36.png"))
            }
            _ => return None,
        };
        cache
            .get_or_init(|| Pixmap::decode_png(bytes).ok())
            .as_ref()
    }
}

fn decode_sheet(bytes: &[u8], metadata: &str) -> Option<Atlas> {
    let sheet = Pixmap::decode_png(bytes).ok()?;
    let index: Vec<Entry> = serde_json::from_str(metadata).ok()?;
    let mut atlas = Atlas::new();
    for (name, size, color, quarter_stroke, positions) in index {
        if positions.is_empty() {
            return None;
        }
        let layers = positions
            .into_iter()
            .map(|[x, y]| sheet.clone_rect(IntRect::from_xywh(x, y, size, size)?))
            .collect::<Option<_>>()?;
        atlas.entry(name).or_default().push(Asset {
            quarter_stroke,
            color,
            size,
            layers,
        });
    }
    Some(atlas)
}

fn decode() -> Option<Atlas> {
    decode_sheet(
        include_bytes!("../assets/lucide.png"),
        include_str!("../assets/lucide.json"),
    )
}

pub fn source_mark(name: &str, size: u32, color: u32) -> Option<&'static Pixmap> {
    static MARKS: OnceLock<Option<Atlas>> = OnceLock::new();
    let atlas = MARKS
        .get_or_init(|| {
            decode_sheet(
                include_bytes!("../assets/source-marks.png"),
                include_str!("../assets/source-marks.json"),
            )
        })
        .as_ref()?;
    atlas
        .get(name)?
        .iter()
        .find(|a| a.size == size && a.color == color)?
        .layers
        .first()
}

pub fn lookup(name: &str, size: u32, stroke: f64, color: u32) -> Option<&'static [Pixmap]> {
    static ICONS: OnceLock<Option<Atlas>> = OnceLock::new();
    ICONS
        .get_or_init(decode)
        .as_ref()?
        .get(name)?
        .iter()
        .find(|a| a.color == color && a.size == size && f64::from(a.quarter_stroke) == stroke * 4.)
        .map(|asset| asset.layers.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab_gradient_repeats_on_the_device_grid_and_keeps_transparent_corners() {
        for y in 0..8 {
            for x in 0..8 {
                let p = lab_mark(x, y).unwrap();
                assert_eq!((p.width(), p.height()), (20, 20));
                assert_eq!(p.pixel(0, 0).unwrap().alpha(), 0);
                assert_eq!(p.pixel(10, 10).unwrap().alpha(), 255);
                assert!(std::ptr::eq(p, lab_mark(x - 8, y + 16).unwrap()));
                assert_ne!(p.data(), lab_mark(x + 1, y).unwrap().data());
            }
        }
    }
    #[test]
    fn settled_symbols_are_isolated_and_dashing_invalidates_cached_ring() {
        let symbols = decode_sheet(
            include_bytes!("../assets/settled.png"),
            include_str!("../assets/settled.json"),
        )
        .unwrap();
        for assets in symbols.values() {
            for asset in assets {
                assert_eq!(asset.layers.len(), 1);
                let p = &asset.layers[0];
                assert_eq!((p.width(), p.height()), (asset.size, asset.size));
                assert_eq!(p.pixel(0, 0).unwrap().alpha(), 0);
                assert!(p.pixels().iter().any(|px| px.alpha() == 255));
            }
        }
        let ring = |phase: IconPhase, fraction| {
            phase
                .ring(Ring::Timer, 52, 0xff9f0aff, fraction)
                .unwrap()
                .data()
        };
        let direct = ring(IconPhase::Direct, 1.);
        for phase in [IconPhase::Panel, IconPhase::Vertical] {
            assert_ne!(ring(phase, 1.), direct);
            assert_eq!(ring(phase, 0.99999), direct);
        }
    }
    #[test]
    fn source_marks_are_separate_from_bare_glyphs_and_have_transparent_corners() {
        for size in [44, 52] {
            let mark = source_mark("file-heart", size, 0x0a84ffff).unwrap();
            assert_eq!(mark.pixel(0, 0).unwrap().alpha(), 0);
            assert_eq!(mark.pixel(size / 2, size / 2).unwrap().alpha(), 255);
            assert_eq!(mark.pixel(2, size / 2).unwrap().red(), 28);
            assert!(lookup("file-heart", size, 1.75, 0x0a84ffff).is_none());
        }
        assert!(source_mark("file-heart", 45, 0x0a84ffff).is_none());
        assert!(source_mark("file-heart", 44, 0xabcdefff).is_none());
    }
    #[test]
    fn closed_rings_are_hollow_and_only_used_for_their_own_color_and_size() {
        for (ring, size, color) in [
            (Ring::Timer, 24, 0xff9f0aff),
            (Ring::Timer, 52, 0xff9f0aff),
            (Ring::Countdown, 36, 0xffffffff),
        ] {
            let p = ring.closed_icon(size, color).unwrap();
            assert_eq!((p.width(), p.height()), (size, size));
            assert!(p.pixels().iter().any(|px| px.alpha() == 255));
            assert_eq!(p.pixel(size / 2, size / 2).unwrap().alpha(), 0);
            assert!(ring.closed_icon(size + 1, color).is_none());
            assert!(ring.closed_icon(size, 0xff0000ff).is_none());
        }
    }
    #[test]
    fn all_sprites_are_distinct_transparent_vector_exports() {
        let source: serde_json::Value = serde_json::from_str(include_str!("icons.json")).unwrap();
        let mut variants = std::collections::HashSet::new();
        for (name, assets) in decode().unwrap() {
            assert!(source[&name].is_string());
            for a in assets {
                assert!(variants.insert((name.clone(), a.color, a.quarter_stroke, a.size)));
                for bitmap in a.layers {
                    assert_eq!((bitmap.width(), bitmap.height()), (a.size, a.size));
                    assert!(bitmap.pixels().iter().any(|p| p.alpha() == 0));
                    assert!(bitmap.pixels().iter().any(|p| p.alpha() > 0));
                }
            }
        }
        assert!(lookup("heart-pulse", 16, 1.75, 0xffd60aff).is_some());
        assert!(lookup("heart-pulse", 17, 1.75, 0xffd60aff).is_none());
        assert_eq!(
            lookup("flask-conical", 24, 1.75, 0xffffffff).unwrap().len(),
            3
        );
        assert_eq!(
            lookup("heart-pulse", 20, 1.75, 0xffffffff).unwrap().len(),
            2
        );
        assert_eq!(
            lookup("arrow-up-right", 16, 1.75, 0x000000ff)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            lookup("arrow-up-right", 15, 2., 0xffffffff).unwrap().len(),
            2
        );
    }
}
