//! SVG dashes use distances on the measured path, not polar angles. Each
//! quarter of the circle is a rational quadratic with weight sqrt(1/2).
//! Work in unit radii so one quarter's measurement serves all four arcs.
use std::f32::consts::{FRAC_PI_2, SQRT_2, TAU};
use tiny_skia::{PathBuilder, Point};

fn quarter(t: f32) -> Point {
    let u = 1. - t;
    let w = SQRT_2 * t * u;
    let denominator = t * t + w + u * u;
    Point::from_xy((t * t + w) / denominator, (u * u + w) / denominator)
}

fn measure(radius: f32, start: f32, end: f32, depth: u8, chords: &mut Vec<(f32, f32)>) {
    let a = quarter(start);
    let b = quarter(end);
    let mid = (start + end) * 0.5;
    let offset = quarter(mid) - super::mul(a + b, 0.5);
    // Use the reference's half-physical-pixel flatness bound on both
    // axes. Bound subdivisions even for an invalid display scale.
    if depth < 8 && radius * offset.x.abs().max(offset.y.abs()) > 0.5 {
        measure(radius, start, mid, depth + 1, chords);
        measure(radius, mid, end, depth + 1, chords);
    } else {
        let v = b - a;
        let length = super::dot(v, v).sqrt();
        chords.push((end, chords.last().map_or(0., |c| c.1) + length));
    }
}

/// Convert the authored fraction of the theoretical circumference into
/// a clockwise sweep from twelve o'clock. Exact TAU suppresses end caps.
pub(super) fn sweep(radius: f32, ratio: f64) -> f32 {
    if !radius.is_finite() || radius <= 0. || !ratio.is_finite() || ratio <= 0. {
        return 0.;
    }
    if ratio >= 1. {
        return TAU;
    }
    let mut chords = Vec::with_capacity(8);
    measure(radius, 0., 1., 0, &mut chords);
    let length = chords.last().map_or(0., |c| c.1);
    let distance = ratio as f32 * TAU;
    if distance >= 4. * length {
        return TAU;
    }
    let whole = (distance / length).floor();
    let target = distance - whole * length;
    let (mut start, mut at) = (0., 0.);
    for (end, next) in chords {
        if target <= next {
            let t = start + (end - start) * ((target - at) / (next - at));
            let p = quarter(t);
            return whole * FRAC_PI_2 + p.x.atan2(p.y);
        }
        (start, at) = (end, next);
    }
    (whole + 1.) * FRAC_PI_2
}

/// Only the last quarter is shortened. Cutting the entire sweep into
/// equal pieces makes already-painted portions wobble as the dash moves.
pub(super) fn append(
    path: &mut PathBuilder,
    center: Point,
    radius: f32,
    angle: f32,
    reverse: bool,
) {
    if angle >= TAU {
        let (from, delta) = if reverse { (TAU, -TAU) } else { (0., TAU) };
        super::arc(path, center, radius, from, delta);
        return;
    }
    let quarters = (angle / FRAC_PI_2).ceil() as i32;
    for i in 0..quarters {
        let j = if reverse { quarters - 1 - i } else { i };
        let start = j as f32 * FRAC_PI_2;
        let end = ((j + 1) as f32 * FRAC_PI_2).min(angle);
        let delta = (end - start).min(FRAC_PI_2);
        if reverse {
            super::arc(path, center, radius, end, -delta);
        } else {
            super::arc(path, center, radius, start, delta);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_dash_boundary_tracks_the_measured_circle() {
        for diameter in [24., 36., 44., 52.] {
            let r = diameter * 18. / 44.;
            assert!(sweep(r, 0.9935) < TAU);
            assert_eq!(sweep(r, 0.9936), TAU);
            assert_eq!(sweep(r, 1499. / 1500.), TAU);
        }
        // Finer subdivision at a larger radius changes the closure point.
        assert!(sweep(80., 0.9936) < TAU);
    }

    #[test]
    fn measuring_does_not_reverse_or_overrun_the_arc() {
        for r in [1., 10., 24., 40., 160.] {
            let mut last = 0.;
            for i in 0..=1000 {
                let angle = sweep(r, f64::from(i) / 1000.);
                assert!(last <= angle && angle <= TAU);
                last = angle;
            }
            assert_eq!(last, TAU);
        }
        assert_eq!(sweep(10., f64::NAN), 0.);
        assert_eq!(sweep(0., 0.5), 0.);
        assert_eq!(sweep(10., -1.), 0.);
        assert_eq!(sweep(10., 2.), TAU);
    }
}
