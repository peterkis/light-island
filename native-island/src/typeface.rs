//! DirectWrite provides the same Windows system font selection and CJK fallback as the reference.
//! The only reusable masks are individual clock digits and the colon. No
//! layout objects, text runs or clinical images live in the font renderer.
use crate::draw::{Align, Rect};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use tiny_skia::Pixmap;
use windows::{
    core::{w, Interface, Result},
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::*,
    },
};
use windows_numerics::Vector2;
mod coverage;
mod glyphs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RasterPath {
    Texture,
    Bitmap,
}

struct Fonts {
    write: IDWriteFactory,
    figures: IDWriteTypography,
    proportional: IDWriteTypography,
    d2d: ID2D1Factory,
    wic: IWICImagingFactory,
    natural: IDWriteRenderingParams1,
    symmetric: IDWriteRenderingParams1,
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: one successful CoInitializeEx per apartment guard.
        // The owning Rc is confined to this thread.
        unsafe { CoUninitialize() }
    }
}

/// Drop graphics interfaces before COM and before the Windows TLS detach
/// callbacks. A second user of the same UI thread shares the same session.
pub struct Session {
    fonts: Fonts,
    _apartment: Apartment,
}
thread_local! {
    static FONTS: RefCell<Weak<Session>> = const {RefCell::new(Weak::new())};
}

impl Fonts {
    fn new() -> Result<Self> {
        // SAFETY: these COM factories and all derived interfaces stay on the UI thread.
        unsafe {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let figures = write.CreateTypography()?;
            figures.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            let proportional = write.CreateTypography()?;
            proportional.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_PROPORTIONAL_FIGURES,
                parameter: 1,
            })?;
            let factory = write.cast::<IDWriteFactory1>()?;
            let params = |mode| {
                factory.CreateCustomRenderingParams(1., 0., 0., 1., DWRITE_PIXEL_GEOMETRY_RGB, mode)
            };
            Ok(Self {
                natural: params(DWRITE_RENDERING_MODE_NATURAL)?,
                symmetric: params(DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC)?,
                proportional,
                write,
                figures,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            })
        }
    }
    fn layout(
        &self,
        text: &str,
        size: f64,
        weight: u16,
        tracking: f64,
        proportional: bool,
    ) -> Result<(IDWriteTextLayout, DWRITE_TEXT_METRICS)> {
        let wide: Vec<_> = text.encode_utf16().collect();
        // SAFETY: DirectWrite copies the counted string into its layout.
        unsafe {
            let family = if size >= 24. && text.is_ascii() {
                w!("Segoe UI Variable Display")
            } else {
                w!("Segoe UI Variable Text")
            };
            let format = self.write.CreateTextFormat(
                family,
                None,
                DWRITE_FONT_WEIGHT(weight.into()),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size as f32,
                w!("zh-CN"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self.write.CreateTextLayout(&wide, &format, 32768., 1024.)?;
            if text.bytes().any(|b| b.is_ascii_digit()) {
                layout.SetTypography(
                    if proportional {
                        &self.proportional
                    } else {
                        &self.figures
                    },
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: wide.len() as u32,
                    },
                )?;
            }
            if tracking != 0. {
                layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(
                    0.,
                    tracking as f32,
                    0.,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: wide.len() as u32,
                    },
                )?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m))
        }
    }
    fn raster(
        &self,
        p: &mut Pixmap,
        text: &str,
        style: Style,
        bounds: Rect,
        preferred: RasterPath,
    ) -> Result<RasterPath> {
        let Style {
            size,
            weight,
            align,
            tracking,
            proportional,
            baseline,
        } = style;
        let (layout, m) = self.layout(text, size, weight, tracking, proportional)?;
        let (w, h) = (p.width(), p.height());
        // SAFETY: DirectWrite draws synchronously on this apartment. Both
        // renderers own their resources until the callback returns.
        unsafe {
            let extra = bounds.w as f32 - m.widthIncludingTrailingWhitespace;
            let x = bounds.x as f32
                + match align {
                    Align::Left => 0.,
                    Align::Center => extra / 2.,
                    // Layout reserves whole 1/64 units for the advance
                    // before snapping the individual glyph origins.
                    Align::Right => {
                        bounds.w as f32 - (m.widthIncludingTrailingWhitespace * 64.).ceil() / 64.
                    }
                };
            let mut y = bounds.y as f32 + (bounds.h as f32 - m.height) * 0.5;
            // The line box is snapped before its owner scales. Round only
            // the baseline, not the horizontal advances or the clip.
            if let Some((center, ratio)) = baseline {
                let mut line = [DWRITE_LINE_METRICS::default()];
                let mut count = 0;
                if layout.GetLineMetrics(Some(&mut line), &mut count).is_ok() && count == 1 {
                    let adjustment = f64::from(line[0].baseline - m.height * 0.5);
                    let base = center + adjustment / ratio;
                    y += ((base.round() - base) * ratio) as f32;
                }
            }
            let paint = |target| {
                let painter: IDWriteTextRenderer = glyphs::RunPainter {
                    scaled: baseline.is_some(),
                    target,
                    // Explicit tracking is already included in the run advances.
                    // Snapping it twice shifts the fallback run after a figure.
                    tabular_origin: (!proportional
                        && tracking == 0.
                        && text.bytes().any(|b| b.is_ascii_digit()))
                    .then_some(x),
                    second_row: if text.chars().nth(1).is_some() {
                        (h / 2) as f32
                    } else {
                        0.
                    },
                    odd: std::cell::Cell::new(false),
                }
                .into();
                layout.Draw(None, &painter, x, y)
            };
            if preferred == RasterPath::Texture {
                let plane = Rc::new(coverage::Coverage::new(w, h));
                if paint(coverage::Target::Mask {
                    factory: self.write.clone(),
                    plane: plane.clone(),
                })
                .is_ok()
                {
                    plane.copy_into(p);
                    return Ok(RasterPath::Texture);
                }
            }
            // Repeat from an untouched surface. No partial results from a
            // failed analysis are carried over to the bitmap fallback.
            let bitmap =
                self.wic
                    .CreateBitmap(w, h, &GUID_WICPixelFormat32bppBGR, WICBitmapCacheOnLoad)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            };
            let rt = self.d2d.CreateWicBitmapRenderTarget(&bitmap, &props)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            let white = rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 1.,
                },
                None,
            )?;
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.,
                g: 0.,
                b: 0.,
                a: 1.,
            }));
            let painted = paint(coverage::Target::Bitmap {
                target: rt.clone(),
                brush: white,
                natural: self.natural.clone(),
                symmetric: self.symmetric.clone(),
            });
            rt.EndDraw(None, None)?;
            painted?;
            bitmap.CopyPixels(std::ptr::null(), 4 * w, p.data_mut())?;
            Ok(RasterPath::Bitmap)
        }
    }
}
/// Rasterize at sixteenth-pixel em sizes, independently of run advances.
pub fn raster_size(size: f64) -> f64 {
    ((size * 16.).round() / 16.).max(1. / 16.)
}

pub fn initialize() -> Result<Rc<Session>> {
    if let Some(session) = FONTS.with(|slot| slot.borrow().upgrade()) {
        return Ok(session);
    }
    // Process UI entry, before any HWNDs or thread-local graphics factories are created.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let apartment = Apartment;
    let session = Rc::new(Session {
        fonts: Fonts::new()?,
        _apartment: apartment,
    });
    FONTS.with(|slot| slot.replace(Rc::downgrade(&session)));
    Ok(session)
}
pub fn measure(text: &str, size: f64, weight: u16, tracking: f64, proportional: bool) -> f64 {
    FONTS
        .with(|f| {
            Some(
                f.borrow()
                    .upgrade()?
                    .fonts
                    .layout(text, size, weight, tracking, proportional)
                    .ok()?
                    .1
                    .widthIncludingTrailingWhitespace as f64,
            )
        })
        .unwrap_or_default()
}
pub struct Style {
    pub size: f64,
    pub weight: u16,
    pub align: Align,
    pub tracking: f64,
    pub proportional: bool,
    pub baseline: Option<(f64, f64)>,
}
pub fn raster(p: &mut Pixmap, text: &str, style: Style, bounds: Rect) -> bool {
    FONTS.with(|f| {
        f.borrow().upgrade().is_some_and(|session| {
            session
                .fonts
                .raster(p, text, style, bounds, RasterPath::Texture)
                .is_ok()
        })
    })
}

struct ClockGlyph {
    symbol: u8,
    size: f64,
    local: Rect,
    mask: Pixmap,
}

/// Per-scene, uncoloured DirectWrite coverage for a fixed numeric alphabet.
/// A phase change within a digit slot must still move the glyph. Use the
/// full fractional local bounds, but never the absolute screen position.
#[derive(Default)]
pub struct ClockGlyphs {
    glyphs: Vec<ClockGlyph>,
    next: usize,
}

impl ClockGlyphs {
    const LIMIT: usize = 44;

    pub fn raster(&mut self, p: &mut Pixmap, text: &str, style: Style, local: Rect) -> bool {
        let [symbol @ (b'0'..=b'9' | b':')] = text.as_bytes() else {
            return raster(p, text, style, local);
        };
        if style.weight != 600
            || !matches!(style.align, Align::Left)
            || style.tracking != 0.
            || style.proportional
            || style.baseline.is_some()
            || p.data().len() > 65536
        {
            return raster(p, text, style, local);
        }
        let size = style.size;
        if let Some(g) = self.glyphs.iter().find(|g| {
            g.symbol == *symbol
                && g.local == local
                && g.size == size
                && g.mask.width() == p.width()
                && g.mask.height() == p.height()
        }) {
            p.data_mut().copy_from_slice(g.mask.data());
            return true;
        }
        if !raster(p, text, style, local) {
            return false;
        }
        let glyph = ClockGlyph {
            symbol: *symbol,
            size,
            local,
            mask: p.clone(),
        };
        if self.glyphs.len() == Self::LIMIT {
            self.glyphs[self.next] = glyph;
            self.next = (self.next + 1) % Self::LIMIT;
        } else {
            self.glyphs.push(glyph);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_coverage_agrees_with_the_bitmap_for_mixed_and_scaled_glyphs() {
        let session = initialize().unwrap();
        for (text, size, align) in [
            ("02:30", 34., Align::Left),
            ("个人工具", 11., Align::Right),
            ("共 3 项 · 12:45", 13., Align::Center),
            ("ABC ×10⁹/L", 12.25, Align::Left),
        ] {
            for phase in [0., 0.25, 0.5, 0.75] {
                let make = || Style {
                    size,
                    weight: 600,
                    align,
                    tracking: 0.,
                    proportional: false,
                    baseline: (phase > 0.).then_some((20., 0.984375)),
                };
                let local = Rect::new(1. + phase, 1.25, 224., 40.);
                let mut direct = Pixmap::new(228, 88).unwrap();
                let mut copy = direct.clone();
                assert_eq!(
                    session
                        .fonts
                        .raster(&mut direct, text, make(), local, RasterPath::Texture)
                        .unwrap(),
                    RasterPath::Texture
                );
                assert_eq!(
                    session
                        .fonts
                        .raster(&mut copy, text, make(), local, RasterPath::Bitmap)
                        .unwrap(),
                    RasterPath::Bitmap
                );
                let a = direct.data().as_chunks::<4>().0;
                let b = copy.data().as_chunks::<4>().0;
                assert!(a.iter().any(|p| p[1] != 0));
                assert_eq!(
                    a.iter().zip(b).position(|(x, y)| x[..3] != y[..3]),
                    None,
                    "{text}, phase {phase}"
                );
            }
        }
    }

    #[test]
    fn clock_masks_track_subpixel_phase_and_exclude_general_text() {
        let _session = initialize().unwrap();
        let mut cache = ClockGlyphs::default();
        let style = || Style {
            size: 13.,
            weight: 600,
            align: Align::Left,
            tracking: 0.,
            proportional: false,
            baseline: None,
        };
        let mut p = Pixmap::new(16, 24).unwrap();
        for j in 0..50 {
            let r = Rect::new(1. + f64::from(j) / 64., 1., 8., 16.);
            let mut expected = Pixmap::new(16, 24).unwrap();
            assert!(raster(&mut expected, "3", style(), r));
            for _ in 0..2 {
                p.data_mut().fill(0);
                assert!(cache.raster(&mut p, "3", style(), r));
                assert_eq!(p.data(), expected.data());
            }
        }
        assert_eq!(cache.glyphs.len(), ClockGlyphs::LIMIT);
        let mut empty = ClockGlyphs::default();
        for label in ["42", "x", "测试"] {
            let mut p = Pixmap::new(48, 48).unwrap();
            assert!(empty.raster(&mut p, label, style(), Rect::new(1., 1., 42., 16.)));
        }
        assert!(empty.glyphs.is_empty());
    }
}
