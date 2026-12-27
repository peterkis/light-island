//! A transient filter over the local content layer, not the window.
//! See animation geometry for the separate, unfiltered shell contour.
use crate::draw::quantize_channel;
use std::sync::LazyLock;
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};

const ONE: u64 = 1 << 24;
pub(crate) const COMPACT_LIMIT: f64 = 2. / 3.;
pub(crate) const RESAMPLE_LIMIT: f64 = 4.;
const SUBTEXELS: u64 = 256;
const HALVE_BELOW: f64 = 0.45;

/// The separable filter writes an intermediate byte surface. Both the
/// compact filter and the final upsample can apply opacity directly.
pub(crate) fn separate_passes(sigma: f64) -> bool {
    sigma > COMPACT_LIMIT && sigma <= RESAMPLE_LIMIT
}

pub(crate) fn single_reduction(sigma: f64) -> bool {
    sigma > RESAMPLE_LIMIT && RESAMPLE_LIMIT / sigma >= HALVE_BELOW
}

pub(crate) fn weights(sigma: f64, unit: u64) -> Vec<u64> {
    let radius = (sigma * 3.).ceil() as usize;
    // Quantize only the mirrored side, retaining exact unit mass at the center.
    let gaussian = |i: usize| (-0.5 * (i as f64 / sigma).powi(2)).exp();
    let norm = unit as f64 / (1. + 2. * (1..=radius).map(gaussian).sum::<f64>());
    let mut k = Vec::with_capacity(radius + 1);
    k.push(0);
    for i in 1..=radius {
        k.push((gaussian(i) * norm).round() as u64);
    }
    k[0] = unit - 2 * k.iter().sum::<u64>();
    k
}

/// Fold the 8-bit texture interpolation fraction into each adjacent pair
/// of taps. Each pair keeps its combined weight. When the radius is odd,
/// the two halves share the center sample (Skia's linear blur layout).
pub(crate) fn linear_weights(sigma: f64) -> Vec<u64> {
    let mut kernel = weights(sigma, ONE);
    let radius = kernel.len() - 1;
    let first = 1 - (radius % 2);
    for i in (first..radius).step_by(2) {
        let copies = if i == 0 { 2 } else { 1 };
        let mass = kernel[i] / copies + kernel[i + 1];
        if let Some(fraction) = (kernel[i + 1] * SUBTEXELS + mass / 2).checked_div(mass) {
            let far = (fraction * mass + SUBTEXELS / 2) / SUBTEXELS;
            kernel[i] = copies * (mass - far);
            kernel[i + 1] = far;
        }
    }
    kernel
}

// For each byte, find the first 8.24 value which rounds to the next
// byte. Derive this monotone table once using the same transfer function
// as solid paint, without rounding individual convolution taps.
pub(crate) static ROUND_UP_AT: LazyLock<[u32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        if i == 255 {
            return u32::MAX;
        }
        let mut lo = (i as u32) << 24;
        let mut hi = lo + (ONE as u32);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if quantize_channel(f64::from(mid) / ONE as f64) > i as u8 {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    })
});

#[inline]
fn transfer(value: u32, cut: &[u32; 256]) -> u8 {
    let n = (value >> 24) as u8;
    n + u8::from(value >= cut[n as usize])
}

#[derive(Clone, Copy, Default)]
struct Pixel(u64, u64);
impl Pixel {
    #[inline]
    fn load(bytes: &[u8]) -> Self {
        Self(
            u64::from(bytes[0]) | (u64::from(bytes[1]) << 32),
            u64::from(bytes[2]) | (u64::from(bytes[3]) << 32),
        )
    }

    #[inline]
    fn store_linear(self, out: &mut [u8], cut: &[u32; 256]) {
        // Keep the accumulator in fixed point until the transfer to the
        // intermediate 8-bit surface. Do not quantize individual taps.
        let channel = |lane: u64| transfer(lane as u32, cut);
        out.copy_from_slice(&[
            channel(self.0),
            channel(self.0 >> 32),
            channel(self.1),
            channel(self.1 >> 32),
        ]);
    }
}

// R,G and B,A are independent 32-bit lanes. A complete channel sum
// cannot exceed 255 * 2^24, so a multiply
// (or a symmetric pair of taps added before multiplication) cannot carry.
fn pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, k: &[u64]) {
    let r = k.len() - 1;
    let cut = &*ROUND_UP_AT;
    let mut samples = vec![Pixel::default(); w + 2 * r];
    for (y, row) in src.chunks_exact(w * 4).enumerate() {
        let mut stop = 0;
        for (x, p) in row.as_chunks::<4>().0.iter().enumerate() {
            samples[x + r] = Pixel::load(p);
            if p[3] != 0 {
                stop = (x + r + 1).min(w);
            }
        }

        // Empty margins are already zero in the scratch layer. Crop
        // horizontal scans to the support of this row and its halo.
        let Some(i) = row.as_chunks::<4>().0.iter().position(|p| p[3] != 0) else {
            continue;
        };
        let start = i.saturating_sub(r);
        for (x, strip) in samples
            .windows(2 * r + 1)
            .enumerate()
            .take(stop)
            .skip(start)
        {
            let mut out = Pixel(strip[r].0 * k[0], strip[r].1 * k[0]);
            for ((a, b), &weight) in strip[..r].iter().rev().zip(&strip[r + 1..]).zip(&k[1..]) {
                out.0 += (a.0 + b.0) * weight;
                out.1 += (a.1 + b.1) * weight;
            }
            out.store_linear(&mut dst[(x * h + y) * 4..][..4], cut);
        }
    }
}

// Symmetric 3x3 or 5x5 support. Quantize products once, then keep
// the central sample at the mass left by the eight symmetric octants.
pub(crate) fn compact_kernel(sigma: f64) -> [u64; 9] {
    let axis = weights(sigma, ONE);
    let mut k = [0; 9];
    for (y, v) in axis.iter().enumerate() {
        for (x, u) in axis.iter().enumerate() {
            k[y * 3 + x] = (u * v + ONE / 2) / ONE;
        }
    }
    k[0] = ONE - 4 * (k[1] + k[2] + k[4] + k[8]) - 8 * k[5];
    k
}

#[inline]
fn line_sum(taps: &[u64], row: &[Pixel], x: usize, r: usize) -> Pixel {
    let mid = row[x];
    let mut out = Pixel(mid.0 * taps[0], mid.1 * taps[0]);
    for d in 1..=r {
        out.0 += (row[x - d].0 + row[x + d].0) * taps[d];
        out.1 += (row[x - d].1 + row[x + d].1) * taps[d];
    }
    out
}

fn compact(p: &mut Pixmap, k: &[u64; 9]) {
    let r = if k[2] == 0 { 1 } else { 2 };
    let n = 2 * r + 1;
    let (w, h) = (p.width() as usize, p.height() as usize);
    // The original pixels from row y-r remain in the ring while we
    // write its filtered result back into the same bitmap.
    let mut window = vec![vec![Pixel::default(); w + 2 * r]; n];
    let cut = &*ROUND_UP_AT;
    let mut spans = vec![(w, 0usize); n];
    let bytes = p.data_mut();
    for y in 0..h + r {
        window.rotate_left(1);
        spans.rotate_left(1);
        // A narrower following row must not inherit any old halo.
        let (lo, hi) = spans[n - 1];
        let incoming = &mut window[n - 1];
        if hi > lo {
            incoming[lo + r..hi + r].fill(Pixel::default());
        }
        spans[n - 1] = (w, 0);
        if y < h {
            let row = &bytes[4 * y * w..4 * (y + 1) * w];
            let mut lo = w;
            let mut hi = 0;
            for (i, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                incoming[r + i] = Pixel::load(pixel);
                if pixel[3] != 0 {
                    lo = lo.min(i);
                    hi = i + 1;
                }
            }
            if hi > lo {
                lo = lo.saturating_sub(r);
                hi = (hi + r).min(w);
                spans[n - 1] = (lo, hi);
            }
        }
        if y < r {
            continue;
        }
        let start = 4 * (y - r) * w;
        let row = &mut bytes[start..start + 4 * w];
        let (lo, hi) = spans
            .iter()
            .fold((w, 0usize), |(a, b), &(l, h)| (a.min(l), b.max(h)));
        row[..4 * lo].fill(0);
        if hi <= lo {
            continue;
        }
        row[4 * hi..].fill(0);
        for (x, dst) in (lo..hi).zip(row[4 * lo..4 * hi].as_chunks_mut::<4>().0) {
            let mut out = line_sum(k, &window[r], x + r, r);
            for d in 1..=r {
                let tap = &k[3 * d..];
                let above = line_sum(tap, &window[r - d], x + r, r);
                let below = line_sum(tap, &window[r + d], x + r, r);
                out.0 += above.0 + below.0;
                out.1 += above.1 + below.1;
            }
            out.store_linear(dst, cut);
        }
    }
}

// Bound the tap count on high-DPI monitors. The authored blur never
// exceeds 12 DIPs, so this only runs when the physical filter is wider.
fn rescale(p: &mut Pixmap, sigma: f64) {
    let (w, h) = (p.width(), p.height());
    let Some(mut half) = Pixmap::new(w.div_ceil(2), h.div_ceil(2)) else {
        return;
    };
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    let sx = half.width() as f32 / w as f32;
    let sy = half.height() as f32 / h as f32;
    half.draw_pixmap(
        0,
        0,
        p.as_ref(),
        &paint,
        Transform::from_scale(sx, sy),
        None,
    );
    gaussian(&mut half, sigma * 0.5);
    p.fill(Color::TRANSPARENT);
    p.draw_pixmap(
        0,
        0,
        half.as_ref(),
        &paint,
        Transform::from_scale(1. / sx, 1. / sy),
        None,
    );
}

pub fn gaussian(p: &mut Pixmap, sigma: f64) {
    if !sigma.is_finite() || sigma < 0.25 {
        return;
    }
    if sigma > 12. {
        rescale(p, sigma.min(96.));
        return;
    }
    if sigma <= COMPACT_LIMIT {
        compact(p, &compact_kernel(sigma));
        return;
    }
    let filter = linear_weights(sigma);
    let (w, h) = (p.width() as usize, p.height() as usize);
    let mut temp = vec![0u8; 4 * w * h];
    pass(p.data(), &mut temp, w, h, &filter);
    p.data_mut().fill(0);
    pass(&temp, p.data_mut(), h, w, &filter);
}

// Rebuild the filtered pixel grid about the source footprint. A reduction
// between 1/2 and 1 needs one bilinear pass; longer reductions first halve
// as often as required. Reuse byte coverage only at actual layer boundaries.
#[derive(Clone, Copy)]
pub(crate) struct SamplingGrid {
    x: f64,
    y: f64,
    scale: f64,
}

impl SamplingGrid {
    pub(crate) fn full(center: (f64, f64)) -> Self {
        Self {
            x: -center.0,
            y: -center.1,
            scale: 1.,
        }
    }

    pub(crate) fn reduction_from(
        self,
        from: Self,
        size: (u32, u32),
        sigma: f64,
    ) -> Option<(Self, (u32, u32))> {
        let scale = RESAMPLE_LIMIT / sigma.min(96.);
        if from.scale <= scale {
            return None;
        }
        let step = if scale < HALVE_BELOW * from.scale {
            from.scale * 0.5
        } else {
            scale
        };
        let x = (self.x * step).floor();
        let y = (self.y * step).floor();
        let nx = ((f64::from(size.0) + self.x) * step).ceil() - x;
        let ny = ((f64::from(size.1) + self.y) * step).ceil() - y;
        Some((Self { x, y, scale: step }, (nx as u32, ny as u32)))
    }

    pub(crate) fn axes(self, to: Self) -> (f64, f64, f64) {
        let ratio = self.scale / to.scale;
        (ratio, to.x * ratio - self.x, to.y * ratio - self.y)
    }
}

pub(crate) fn axis(i: usize, offset: f64, length: usize, ratio: f64) -> (usize, usize, u64) {
    let p = ((i as f64 + 0.5) * ratio + offset - 0.5).clamp(0., (length - 1) as f64);
    let a = p.floor() as usize;
    let fraction = ((p - a as f64) * SUBTEXELS as f64).round() as u64;
    (a, (a + 1).min(length - 1), fraction)
}

fn sample(src: &Pixmap, dst: &mut Pixmap, from: SamplingGrid, to: SamplingGrid, opacity: f64) {
    let (ratio, dx, dy) = from.axes(to);
    let (width, height) = (src.width() as usize, src.height() as usize);
    let stride = dst.width() as usize * 4;
    let col: Vec<_> = (0..stride / 4).map(|i| axis(i, dx, width, ratio)).collect();
    let data = src.data();
    let fade = opacity / (SUBTEXELS * SUBTEXELS) as f64;
    let cut = &*ROUND_UP_AT;
    for (y, row) in dst.data_mut().chunks_exact_mut(stride).enumerate() {
        let (a, b, t) = axis(y, dy, height, ratio);
        let r1 = &data[4 * a * width..][..4 * width];
        let r2 = &data[4 * b * width..][..4 * width];
        for (px, &(p, q, u)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&col) {
            let line = |r: &[u8]| {
                let l = Pixel::load(&r[4 * p..]);
                let h = Pixel::load(&r[4 * q..]);
                Pixel(
                    l.0 * (SUBTEXELS - u) + h.0 * u,
                    l.1 * (SUBTEXELS - u) + h.1 * u,
                )
            };
            let l = line(r1);
            let h = line(r2);
            let v = Pixel(
                l.0 * (SUBTEXELS - t) + h.0 * t,
                l.1 * (SUBTEXELS - t) + h.1 * t,
            );
            if v.0 | v.1 == 0 {
                px.fill(0);
            } else if opacity == 1. {
                // Two 8-bit interpolation axes yield 16 fractional
                // bits. Promote both independent lanes to 8.24.
                Pixel(v.0 << 8, v.1 << 8).store_linear(px, cut);
            } else {
                let channel = |lane: u64| quantize_channel(f64::from(lane as u32) * fade);
                px.copy_from_slice(&[
                    channel(v.0),
                    channel(v.0 >> 32),
                    channel(v.1),
                    channel(v.1 >> 32),
                ]);
            }
        }
    }
}

/// Move a small isolated graphic once on the same subtexel grid as the
/// outer filter. Its layer has a transparent gutter around the artwork.
/// Combine opacity with the interpolation before quantizing to a byte.
pub(crate) fn translate(image: &mut Pixmap, offset: (f64, f64), opacity: f64) {
    let mut dst = Pixmap::new(image.width(), image.height()).expect("existing pixmap dimensions");
    sample(
        image,
        &mut dst,
        SamplingGrid::full((0., 0.)),
        SamplingGrid::full(offset),
        opacity,
    );
    *image = dst;
}

/// Wide blurs run on a reduced grid, matching the centered resampling in
/// Skia's FilterResult::rescale. Fold opacity into the final interpolation
/// so faint colors are rounded only once. A false result leaves the input
/// intact for the native-resolution pass.
pub(crate) fn blur_and_fade(
    image: &mut Pixmap,
    sigma: f64,
    center: (f64, f64),
    opacity: f64,
) -> bool {
    if !sigma.is_finite() || sigma <= RESAMPLE_LIMIT {
        return false;
    }
    let full = SamplingGrid::full(center);
    let size = (image.width(), image.height());
    let mut source = None;
    let mut from = full;
    while let Some((next, (w, h))) = full.reduction_from(from, size, sigma) {
        let Some(mut tmp) = Pixmap::new(w, h) else {
            return false;
        };
        sample(source.as_ref().unwrap_or(image), &mut tmp, from, next, 1.);
        source = Some(tmp);
        from = next;
    }
    let Some(mut low) = source else { return false };
    gaussian(&mut low, RESAMPLE_LIMIT);
    sample(&low, image, from, full, opacity);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_group_interpolates_color_and_opacity_once() {
        let mut p = Pixmap::new(6, 6).unwrap();
        p.data_mut()[(2 * 6 + 2) * 4..][..4].copy_from_slice(&[160, 128, 64, 192]);
        translate(&mut p, (0.25, -0.5), 0.5);
        for y in 1..=2 {
            let left = p.pixel(2, y).unwrap();
            let right = p.pixel(3, y).unwrap();
            assert_eq!(
                [left.red(), left.green(), left.blue(), left.alpha()],
                [30, 24, 12, 36]
            );
            assert_eq!(
                [right.red(), right.green(), right.blue(), right.alpha()],
                [10, 8, 4, 12]
            );
        }
        assert_eq!(p.pixels().iter().filter(|v| v.alpha() > 0).count(), 4);
    }

    #[test]
    fn fixed_point_transfer_matches_both_sides_of_every_rounding_boundary() {
        for (byte, &threshold) in ROUND_UP_AT.iter().enumerate().take(255) {
            for v in [threshold - 1, threshold, threshold + 1] {
                let result = transfer(v, &ROUND_UP_AT);
                assert_eq!(result, quantize_channel(f64::from(v) / ONE as f64));
                assert_eq!(usize::from(result), byte + usize::from(v >= threshold));
            }
        }
        assert_eq!(transfer(0, &ROUND_UP_AT), 0);
        assert_eq!(transfer(255 << 24, &ROUND_UP_AT), 255);
    }

    #[test]
    fn rolling_rows_match_direct_convolution_across_empty_and_clipped_spans() {
        for (w, h) in [(1, 1), (2, 9), (13, 2), (31, 37)] {
            let mut source = Pixmap::new(w, h).unwrap();
            for y in 0..h {
                for x in 0..w {
                    if (x + 3 * y) % 7 == 0 && !(5..12).contains(&y) {
                        let v = ((x * 83 + y * 11) % 256) as u8;
                        let i = 4 * (y * w + x) as usize;
                        source.data_mut()[i..i + 4].copy_from_slice(&[v, 0, v / 2, 255]);
                    }
                }
            }
            for sigma in [0.25, 0.33, 0.45, COMPACT_LIMIT] {
                let mut filtered = source.clone();
                gaussian(&mut filtered, sigma);
                let k = weights(sigma, ONE);
                let radius = k.len() - 1;
                // Construct the full grid independently, including the
                // center correction after all reflected weights round.
                let mut center = ONE;
                let coefficient = |x: usize, y: usize| (k[x] * k[y] + ONE / 2) / ONE;
                for dy in 0..=radius * 2 {
                    for dx in 0..=radius * 2 {
                        if dx != radius || dy != radius {
                            center -= coefficient(dx.abs_diff(radius), dy.abs_diff(radius));
                        }
                    }
                }
                for y in 0..h {
                    for x in 0..w {
                        let mut sum = [0; 4];
                        for j in y.saturating_sub(radius as u32)..=(y + radius as u32).min(h - 1) {
                            for i in
                                x.saturating_sub(radius as u32)..=(x + radius as u32).min(w - 1)
                            {
                                let weight = if x == i && y == j {
                                    center
                                } else {
                                    coefficient(x.abs_diff(i) as usize, y.abs_diff(j) as usize)
                                };
                                let at = 4 * (j * w + i) as usize;
                                for (v, &input) in sum.iter_mut().zip(&source.data()[at..at + 4]) {
                                    *v += u64::from(input) * weight;
                                }
                            }
                        }
                        let at = 4 * (y * w + x) as usize;
                        assert_eq!(
                            &filtered.data()[at..at + 4],
                            &sum.map(|v| quantize_channel(v as f64 / ONE as f64))
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn wide_layer_preserves_constant_color_and_fades_once() {
        for sigma in [4.01, 7.25, 9.5, 12.] {
            let mut image = Pixmap::new(113, 115).unwrap();
            image.fill(Color::from_rgba8(255, 190, 64, 255));
            assert!(blur_and_fade(&mut image, sigma, (56.5, 57.5), 128. / 255.));
            let middle = image.pixel(56, 57).unwrap();
            assert_eq!(
                [middle.red(), middle.green(), middle.blue(), middle.alpha()],
                [128, 95, 32, 128]
            );
            for p in image.pixels() {
                assert!(p.blue() <= p.green() && p.green() <= p.red());
                assert_eq!(p.red(), p.alpha());
            }
            assert!(image.pixel(0, 0).unwrap().alpha() < middle.alpha());
        }
    }

    #[test]
    fn narrow_filter_retains_original_layer_for_full_resolution() {
        let mut image = Pixmap::new(9, 11).unwrap();
        image.fill(Color::from_rgba8(50, 70, 90, 255));
        let expected = image.clone();
        for sigma in [0., 1., 4., f64::NAN] {
            assert!(!blur_and_fade(&mut image, sigma, (4.5, 5.5), 0.25));
            assert_eq!(image.data(), expected.data());
        }
    }

    #[test]
    fn quantization_preserves_unit_mass() {
        for i in 25..=1200 {
            let sigma = i as f64 / 100.;
            let unit = if sigma <= 2. / 3. { 1 << 12 } else { ONE };
            let k = weights(sigma, unit);
            assert_eq!(k[0] + 2 * k[1..].iter().sum::<u64>(), unit);
            if sigma <= COMPACT_LIMIT {
                let k = compact_kernel(sigma);
                assert_eq!(k[0] + 4 * (k[1] + k[2] + k[4] + k[8]) + 8 * k[5], ONE);
                assert_eq!([k[1], k[2], k[5]], [k[3], k[6], k[7]]);
            }
            let paired = linear_weights(sigma);
            assert_eq!(paired[0] + 2 * paired[1..].iter().sum::<u64>(), ONE);
        }
    }

    #[test]
    fn linear_taps_preserve_pair_mass_and_share_an_odd_radius_center() {
        for sigma in [0.9, 1.1, 1.5, 2., 2.75, 4.] {
            let raw = weights(sigma, ONE);
            let paired = linear_weights(sigma);
            let radius = raw.len() - 1;
            if radius % 2 == 0 {
                assert_eq!(paired[0], raw[0]);
            }
            for i in (1 - radius % 2..radius).step_by(2) {
                let divis = if i == 0 { 2 } else { 1 };
                let sum = raw[i] / divis + raw[i + 1];
                assert_eq!(sum, paired[i] / divis + paired[i + 1]);
                let steps = paired[i + 1] as f64 / sum as f64 * 256.;
                assert!((steps - steps.round()).abs() <= 128. / sum as f64 + 1e-10);
            }
        }
    }

    #[test]
    fn reduction_grid_samples_at_subtexel_precision() {
        let mut source = Pixmap::new(2, 1).unwrap();
        source.data_mut()[4..].fill(255);
        let mut pixel = Pixmap::new(1, 1).unwrap();
        let origin = SamplingGrid {
            x: 0.,
            y: 0.,
            scale: 1.,
        };
        for (x, expected) in [(0., 0), (0.499, 128), (0.497, 127), (1., 255)] {
            sample(
                &source,
                &mut pixel,
                origin,
                SamplingGrid { x, ..origin },
                1.,
            );
            assert_eq!(pixel.data(), &[expected; 4]);
        }
    }

    #[test]
    fn impulse_is_centered_and_preserves_premultiplied_channels() {
        for sigma in [0.0, 0.5, 0.66, 0.67, 1.3, 2.4, 3.9, 4.001, 5.5, 8., 12.] {
            let mut p = Pixmap::new(83, 83).unwrap();
            for y in 40..=42 {
                for x in 40..=42 {
                    let i = 4 * (y * 83 + x);
                    p.data_mut()[i..i + 4].copy_from_slice(&[255, 128, 32, 255]);
                }
            }
            gaussian(&mut p, sigma);
            for (i, value) in p.pixels().iter().enumerate() {
                let (x, y) = (i % 83, i / 83);
                assert_eq!(*value, p.pixels()[(82 - y) * 83 + 82 - x]);
                assert_eq!(value.alpha(), value.red());
                assert!(value.blue() <= value.green() && value.green() <= value.red());
            }
            assert!(p.pixels()[41 * 83 + 41].alpha() > 0);
        }
    }

    #[test]
    fn transparent_halo_does_not_bleed_between_scanlines() {
        for sigma in [0.6, 1., 4., 8., 12., 15., 24.] {
            let mut p = Pixmap::new(401, 109).unwrap();
            p.fill(Color::from_rgba8(255, 255, 255, 255));
            gaussian(&mut p, sigma);
            let x = 200;
            let y = 54;
            assert!(p.pixels()[y * 401 + x].alpha() > 230);
            assert!(p.pixels()[0].alpha() < p.pixels()[y * 401 + x].alpha());
            let mut small = Pixmap::new(1, 2).unwrap();
            gaussian(&mut small, sigma);
            assert!(small.data().iter().all(|v| *v == 0));
        }
    }
}
