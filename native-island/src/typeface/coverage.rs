//! DirectWrite can export subpixel coverage without constructing a bitmap
//! render target. Mixed or unsupported runs can still use the original WIC
//! path. Both methods use the same hinting and glyph placement.
use super::*;

/// A short-lived mask for just one text layout. The three subpixels are
/// in RGB order. No layout, text or source-dependent mask is cached here.
pub(super) struct Coverage {
    size: (u32, u32),
    data: RefCell<Vec<u8>>,
}
impl Coverage {
    pub(super) fn new(w: u32, h: u32) -> Self {
        Self {
            size: (w, h),
            data: RefCell::new(Vec::new()),
        }
    }

    pub(super) fn copy_into(&self, mask: &mut Pixmap) {
        mask.data_mut().fill(0);
        let data = self.data.borrow();
        let pixels = mask.data_mut().as_chunks_mut::<4>().0;
        for (pixel, rgb) in pixels.iter_mut().zip(data.as_chunks::<3>().0) {
            pixel.copy_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
        }
    }

    fn capture(&self, analysis: &IDWriteGlyphRunAnalysis) -> Result<()> {
        let (w, h) = self.size;
        let rect = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: w as i32,
            bottom: h as i32,
        };
        let mut dst = self.data.borrow_mut();
        // SAFETY: the rectangle is confined to this layout's scratch
        // surface. Each pixel has exactly three output bytes. The
        // DirectWrite API consumes the buffer before returning.
        unsafe {
            // An antialiased texture alone would omit these glyphs.
            // Redraw the entire layout if even one run needs the bitmap path.
            let mono = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
            if mono.right > mono.left && mono.bottom > mono.top {
                return Err(windows::Win32::Foundation::E_NOTIMPL.into());
            }
            let ty = DWRITE_TEXTURE_CLEARTYPE_3x1;
            if dst.is_empty() {
                dst.resize(w as usize * h as usize * 3, 0);
                return analysis.CreateAlphaTexture(ty, &rect, &mut dst);
            }
            // A fallback font can split one label into multiple runs.
            // Preserve the source-over order of the corresponding masks.
            let mut ink = vec![0u8; dst.len()];
            analysis.CreateAlphaTexture(ty, &rect, &mut ink)?;
            for (d, s) in dst.iter_mut().zip(ink) {
                if s != 0 {
                    *d = s + ((u16::from(*d) * u16::from(255 - s) + 127) / 255) as u8;
                }
            }
            Ok(())
        }
    }
}

pub(super) enum Target {
    Mask {
        factory: IDWriteFactory,
        plane: Rc<Coverage>,
    },
    Bitmap {
        target: ID2D1RenderTarget,
        brush: ID2D1SolidColorBrush,
        natural: IDWriteRenderingParams1,
        symmetric: IDWriteRenderingParams1,
    },
}

impl Target {
    /// # Safety
    /// The glyph run and its buffers must stay live until this call returns.
    pub(super) unsafe fn paint(
        &self,
        run: *const DWRITE_GLYPH_RUN,
        mode: DWRITE_MEASURING_MODE,
        x: f32,
        y: f32,
        smooth: bool,
    ) -> Result<()> {
        // SAFETY: this is invoked only by the synchronous DrawGlyphRun
        // callback while the font face, advances and offsets are all live.
        unsafe {
            match self {
                Self::Mask { factory, plane } => {
                    let render = if smooth {
                        DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC
                    } else {
                        DWRITE_RENDERING_MODE_NATURAL
                    };
                    let analysis =
                        factory.CreateGlyphRunAnalysis(run, 1., None, render, mode, x, y)?;
                    plane.capture(&analysis)
                }
                Self::Bitmap {
                    target,
                    brush,
                    natural,
                    symmetric,
                } => {
                    target.SetTextRenderingParams(if smooth { symmetric } else { natural });
                    target.DrawGlyphRun(Vector2 { X: x, Y: y }, run, brush, mode);
                    Ok(())
                }
            }
        }
    }
}
