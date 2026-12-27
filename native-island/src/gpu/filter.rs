//! Match the software filter at each intermediate 8-bit boundary. Coefficients,
//! grid origin and opacity precision come from the same Rust functions.
use super::*;
use crate::blur::{self, SamplingGrid};

/// For the last upsample, compare directly in the 8.16 interpolation
/// domain. This avoids device-specific rounding for faint blended text.
fn fade_boundaries(alpha: f64) -> [u32; 256] {
    let max = 255u32 << 16;
    let scale = alpha / 65536.;
    std::array::from_fn(|i| {
        if i == 255 || i as u8 >= crate::draw::quantize_channel(255. * alpha) {
            return u32::MAX;
        }
        let mut lo = 0;
        let mut hi = max + 1;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if crate::draw::quantize_channel(f64::from(mid) * scale) > i as u8 {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    })
}

struct Passes<'a> {
    p: &'a Pipeline,
    s: &'a mut Scratch,
    source: usize,
    size: Size,
}

impl Passes<'_> {
    fn pass(&mut self, pixel: &ID3D11PixelShader, size: Size, params: &Parameters) -> Result<()> {
        let src = self.s.panel[self.source].as_ref().ok_or(E_FAIL)?;
        let dst = self.s.panel[1 - self.source].as_ref().ok_or(E_FAIL)?;
        self.p.draw(
            dst.target.as_ref().ok_or(E_FAIL)?,
            size,
            pixel,
            [
                Some(&src.view),
                None,
                None,
                self.s.axes.as_ref().map(|a| &a.view),
            ],
            params,
        );
        self.source = 1 - self.source;
        self.size = size;
        Ok(())
    }

    fn gaussian(&mut self, sigma: f64) -> Result<()> {
        let mut params = Parameters::new(self.size);
        params.cut = *blur::ROUND_UP_AT;
        if sigma <= blur::COMPACT_LIMIT {
            let kernel = blur::compact_kernel(sigma);
            params.radius = if kernel[2] == 0 { 1 } else { 2 };
            for (dst, weight) in params.taps.iter_mut().zip(kernel) {
                *dst = weight as u32;
            }
            return self.pass(&self.p.compact, self.size, &params);
        }
        let weights = blur::linear_weights(sigma);
        if weights.len() > params.taps.len() {
            return Err(E_INVALIDARG.into());
        }
        params.radius = (weights.len() - 1) as u32;
        for (dst, weight) in params.taps.iter_mut().zip(weights) {
            *dst = weight as u32;
        }
        self.pass(&self.p.gaussian, self.size, &params)?;
        params.vertical = 1;
        self.pass(&self.p.gaussian, self.size, &params)
    }

    fn sample(
        &mut self,
        from: SamplingGrid,
        to: SamplingGrid,
        size: Size,
        alpha: f64,
    ) -> Result<()> {
        let (ratio, dx, dy) = from.axes(to);
        let n = size.0.max(size.1);
        let data = &mut self.s.axis_data;
        data.resize(n as usize * 8, 0);
        let (cols, rows) = data.split_at_mut(n as usize * 4);
        for (bytes, out_len, offset, in_len) in [
            (cols, size.0, dx, self.size.0),
            (rows, size.1, dy, self.size.1),
        ] {
            for (i, chunk) in bytes
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .take(out_len as usize)
                .enumerate()
            {
                let (a, _, t) = blur::axis(i, offset, in_len as usize, ratio);
                chunk.copy_from_slice(&((a as u32) * 256 + t as u32).to_le_bytes());
            }
        }
        let table = Image::fit(
            &mut self.s.axes,
            &self.p.device,
            (n, 2),
            DXGI_FORMAT_R32_UINT,
            false,
        )?;
        table.upload(&self.p.context, (n, 2), data)?;
        let mut params = Parameters::new(self.size);
        params.fade = alpha as f32;
        params.cut = if alpha == 1. {
            *blur::ROUND_UP_AT
        } else {
            fade_boundaries(alpha)
        };
        self.pass(&self.p.resample, size, &params)
    }
}

pub(super) fn paint(
    p: &Pipeline,
    s: &mut Scratch,
    panel: &Panel,
    params: &mut Parameters,
) -> Result<ID3D11ShaderResourceView> {
    let (w, h) = (panel.image.width(), panel.image.height());
    let size = (w, h);
    // The destination rect is scan-converted on the 26.6 grid. Sampling
    // uses the unrounded offset even when an edge lies on a half pixel.
    let row = |y: f32| ((y * 64.) as i32 + 32) >> 6;
    params.clip_rows = [row(panel.top), row(panel.top + h as f32)];
    params.source_top = panel.top;
    params.origin = [panel.left, 0];
    params.layer_size = [w, h];
    params.layer_alpha = panel.alpha as f32;
    if panel.alpha < 1. && panel.sigma <= blur::RESAMPLE_LIMIT {
        for (word, bytes) in params
            .opacity_table
            .iter_mut()
            .zip(Panel::fade(panel.alpha).as_chunks::<4>().0)
        {
            *word = u32::from_le_bytes(*bytes);
        }
    }
    // Rounding each extent outwards on a reduced grid may add one pixel.
    let src = Image::fit(&mut s.panel[0], &p.device, (w + 1, h + 1), COLOR, true)?;
    src.upload(&p.context, size, panel.image.data())?;
    if panel.sigma < 0.25 {
        return Ok(src.view.clone());
    }
    Image::fit(&mut s.panel[1], &p.device, (w + 1, h + 1), COLOR, true)?;
    let mut passes = Passes {
        p,
        s,
        source: 0,
        size,
    };
    let full = SamplingGrid::full(panel.center);
    let mut grid = full;
    let mut reduced = false;
    while let Some((next, extent)) = full.reduction_from(grid, size, panel.sigma) {
        passes.sample(grid, next, extent, 1.)?;
        reduced = true;
        grid = next;
    }
    passes.gaussian(panel.sigma.min(blur::RESAMPLE_LIMIT))?;
    if reduced {
        passes.sample(grid, full, size, panel.alpha)?;
        params.layer_alpha = 1.;
    }
    Ok(passes.s.panel[passes.source]
        .as_ref()
        .ok_or(E_FAIL)?
        .view
        .clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opacity_cutoffs_match_quantization_even_next_to_a_half_step() {
        for alpha in [0., 0.0001, 0.073, 0.1568, 0.5, 0.9989, 1.] {
            let cut = fade_boundaries(alpha);
            for (i, &v) in cut.iter().enumerate() {
                let convert =
                    |n: u32| crate::draw::quantize_channel(f64::from(n) * (alpha / 65536.));
                if v == u32::MAX {
                    assert!(convert(255 << 16) <= i as u8);
                } else {
                    assert_eq!(convert(v - 1), i as u8);
                    assert_eq!(convert(v), i as u8 + 1);
                }
            }
        }
    }
}
