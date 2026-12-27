//! Keep DirectWrite shaping and fallback, but place each glyph on the
//! quarter-pixel grid used for the original transparent layer.
use super::*;
use std::ffi::c_void;
use windows_core::{implement, IUnknown, Ref, BOOL};

#[implement(IDWriteTextRenderer)]
pub(super) struct RunPainter {
    pub target: coverage::Target,
    pub scaled: bool,
    pub tabular_origin: Option<f32>,
    pub second_row: f32,
    pub odd: std::cell::Cell<bool>,
}

impl IDWritePixelSnapping_Impl for RunPainter_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(false.into())
    }
    fn GetCurrentTransform(&self, _: *const c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        // SAFETY: DirectWrite supplies the writable matrix for this callback.
        unsafe {
            transform.write(DWRITE_MATRIX {
                m11: 1.,
                m22: 1.,
                ..Default::default()
            });
        }
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.)
    }
}

fn align_run(
    x: f32,
    advances: &[f32],
    offsets: &mut [DWRITE_GLYPH_OFFSET],
    tabular_origin: Option<f32>,
) {
    // A tabular run following a fallback run starts after the preceding
    // inline advance has been allocated in whole 1/64 layout units.
    // Keep the original origin (including any scroll transform) unchanged.
    let bias = tabular_origin.map_or(0., |origin| {
        let advance = x - origin;
        (advance * 64.).ceil() / 64. - advance
    });
    let mut pen = x;
    for (offset, advance) in offsets.iter_mut().zip(advances) {
        let position = pen + offset.advanceOffset + bias;
        offset.advanceOffset = (position * 4.).round() * 0.25 - pen;
        pen += advance;
    }
}

// The OpenType grid-fitting table gives a separate symmetric-smoothing
// threshold for each font face, including fallback faces in mixed runs.
fn symmetric_range(bytes: &[u8], px: u16) -> Option<bool> {
    let word = |b: &[u8]| u16::from_be_bytes([b[0], b[1]]);
    let head = bytes.get(..4)?;
    if word(head) != 1 {
        return None;
    }
    let n = usize::from(word(&head[2..]));
    let row = bytes
        .get(4..4 + n * 4)?
        .as_chunks::<4>()
        .0
        .iter()
        .find(|r| word(*r) >= px)?;
    Some(word(&row[2..]) & 8 != 0)
}
fn symmetric(face: &IDWriteFontFace, size: f32) -> Option<bool> {
    let (mut pointer, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
    let mut count = 0;
    let mut present = BOOL::default();
    // SAFETY: the table is owned by the font face until ReleaseFontTable.
    // No slice escapes the parser, even with truncated or invalid ranges.
    unsafe {
        face.TryGetFontTable(
            u32::from_le_bytes(*b"gasp"),
            &mut pointer,
            &mut count,
            &mut context,
            &mut present,
        )
        .ok()?;
        if !present.as_bool() {
            return None;
        }
        let result = if pointer.is_null() {
            None
        } else {
            let bytes = std::slice::from_raw_parts(pointer.cast::<u8>(), count as usize);
            symmetric_range(bytes, size.round() as u16)
        };
        face.ReleaseFontTable(context);
        result
    }
}

impl IDWriteTextRenderer_Impl for RunPainter_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        mode: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        // SAFETY: DirectWrite owns this run and all its arrays for the
        // duration of the synchronous callback. The modified local copy
        // borrows the same font face; the field is ManuallyDrop.
        unsafe {
            let mut local = run.read();
            // Only the bitmap size is quantized. The run already contains
            // the advances from the continuous layer transform.
            if self.scaled {
                local.fontEmSize = raster_size(f64::from(local.fontEmSize)) as f32;
            }
            let size = local.fontEmSize;
            let smooth = local
                .fontFace
                .as_ref()
                .and_then(|face| symmetric(face, size))
                .unwrap_or(size > 20.);
            let n = local.glyphCount as usize;
            if n == 0 {
                return Ok(());
            }
            if local.glyphAdvances.is_null()
                || local.bidiLevel & 1 != 0
                || local.isSideways.as_bool()
            {
                return self.target.paint(run, mode, x, y, smooth);
            }
            let advances = std::slice::from_raw_parts(local.glyphAdvances, n);
            let mut offsets = if local.glyphOffsets.is_null() {
                vec![DWRITE_GLYPH_OFFSET::default(); n]
            } else {
                std::slice::from_raw_parts(local.glyphOffsets, n).to_vec()
            };
            align_run(x, advances, &mut offsets, self.tabular_origin);
            // Blend overlapping antialiasing fringes after applying the
            // transfer function to each glyph, not to a merged mask.
            if self.second_row > 0. {
                let mut odd = self.odd.get();
                for offset in &mut offsets {
                    if odd {
                        offset.ascenderOffset -= self.second_row;
                    }
                    odd = !odd;
                }
                self.odd.set(odd);
            }
            local.glyphOffsets = offsets.as_ptr();
            self.target.paint(&local, mode, x, y, smooth)?;
        }
        Ok(())
    }
    // The plain text primitive never requests decorations or inline objects.
    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<'_, IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smoothing_follows_the_selected_font_and_ppem() {
        let ranges = [0, 1, 0, 2, 0, 16, 0, 7, 255, 255, 0, 11];
        assert_eq!(symmetric_range(&ranges, 16), Some(false));
        assert_eq!(symmetric_range(&ranges, 17), Some(true));
        for n in 0..ranges.len() {
            assert_eq!(symmetric_range(&ranges[..n], 17), None);
        }
        assert_eq!(symmetric_range(&[0, 0, 0, 0], 14), None);
    }
    #[test]
    fn scaled_text_keeps_its_advance_when_ink_rounds_to_the_same_em() {
        let em = 13.024;
        assert_eq!(raster_size(em), 13.);
        let mut offsets = [DWRITE_GLYPH_OFFSET::default(); 9];
        align_run(0., &[em as f32; 9], &mut offsets, None);
        let last = 8. * em as f32 + offsets[8].advanceOffset;
        assert!((last - 104.25).abs() < 0.001);
    }

    #[test]
    fn snap_each_glyph_without_rounding_its_advance() {
        let advances = [11.1; 5];
        let mut offsets = [DWRITE_GLYPH_OFFSET::default(); 5];
        align_run(0., &advances, &mut offsets, None);
        let mut x = 0.;
        for (i, d) in offsets.iter().enumerate() {
            assert_eq!(x + d.advanceOffset, [0., 11., 22.25, 33.25, 44.5][i]);
            x += advances[i];
        }
    }
    #[test]
    fn tabular_fallback_reserves_the_preceding_run_without_rounding_each_digit() {
        let mut offsets = [DWRITE_GLYPH_OFFSET::default(); 3];
        let pen = 43.17383;
        let widths = [3.01318, 5.92969, 5.92969];
        align_run(pen, &widths, &mut offsets, Some(1.));
        assert_eq!(
            pen + widths[0] + widths[1] + offsets[2].advanceOffset,
            52.25
        );
        offsets[0] = DWRITE_GLYPH_OFFSET::default();
        align_run(1.117, &widths[..1], &mut offsets[..1], Some(1.117));
        assert_eq!(1.117 + offsets[0].advanceOffset, 1.);
    }
}
