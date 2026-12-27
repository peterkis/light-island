//! Half-coverage rounding for short diagonal edges on the reference GPU.
//! The profile contains no locations or outlines. It enumerates synthetic
//! triangles in a local quarter-pixel grid. See generate-native-coverage.mjs.
use tiny_skia::Point;

const LIMIT: usize = 16;
const HEADER: usize = LIMIT * LIMIT * 2;
const PROFILE: &[u8; 4096] = include_bytes!("../../assets/triangle-coverage.bin");

// Both triangles must agree which primitive owns a shared ramp. At an
// exact half-pixel tie D3D11's interpolation precision can decide which
// of 127 and 128 is written. See generate-native-coverage.mjs --shared.
const REACH: i32 = 20;
const STRIDE: usize = (2 * REACH + 1) as usize;
// The 512-byte offset table addresses 248 distinct midpoint locations
// along elongated strips. Each location packs two major axes, four
// quadrants, two connector directions and both coverage orientations.
const STARTS: usize = STRIDE * STRIDE * 8;
const LONG: usize = STARTS + 32 * 16;
const EDGES: &[u8; LONG + 248 * 4] = include_bytes!("../../assets/shared-coverage.bin");
pub(super) fn long_half(rail: Point, join: Point, weight: f32, inside: bool) -> Option<u8> {
    let (dx, dy) = ((rail.x * 4.) as i32, (rail.y * 4.) as i32);
    let (w, h) = (dx.unsigned_abs() as usize, dy.unsigned_abs() as usize);
    let (major, minor) = (w.max(h), w.min(h));
    if !(17..=48).contains(&major) || !(1..=16).contains(&minor) {
        return None;
    }
    let (normal, tangent) = if w < h {
        (join.x, join.y)
    } else {
        (join.y, join.x)
    };
    if normal.abs() != 1. || tangent != 0. {
        return None;
    }
    let (mut span, mut b) = (major, minor);
    while b != 0 {
        (span, b) = (b, span % b)
    }
    let sample = (weight * span as f32).round() as usize;
    if sample == 0 || 2 * sample >= span {
        return None;
    }
    let offset = usize::from(EDGES[STARTS + (major - 17) * 16 + minor - 1]) + sample - 1;
    let bit = 16 * usize::from(w < h)
        + 8 * usize::from(dx < 0)
        + 4 * usize::from(dy < 0)
        + 2 * usize::from(normal < 0.)
        + usize::from(inside);
    Some(128 - ((EDGES[LONG + 4 * offset + bit / 8] >> (bit % 8)) & 1))
}
const JOINS: [[i32; 2]; 16] = [
    [-4, -2],
    [-4, 0],
    [-4, 2],
    [-2, -4],
    [-2, -2],
    [-2, 2],
    [-2, 4],
    [0, -4],
    [0, 4],
    [2, -4],
    [2, -2],
    [2, 2],
    [2, 4],
    [4, -2],
    [4, 0],
    [4, 2],
];
pub(super) fn shared(rail: Point, join: Point, diagonal: bool, inside: bool) -> Option<u8> {
    let quarters = |p: Point| [(p.x * 4.) as i32, (p.y * 4.) as i32];
    let [dx, dy] = quarters(rail);
    if !(-REACH..=REACH).contains(&dx) || !(-REACH..=REACH).contains(&dy) {
        return None;
    }
    let index = JOINS.iter().position(|&v| v == quarters(join))?;
    let word = (dx + REACH) as usize * STRIDE + (dy + REACH) as usize;
    let bit = 4 * index + 2 * usize::from(diagonal) + usize::from(inside);
    Some(128 - ((EDGES[8 * word + bit / 8] >> (bit % 8)) & 1))
}

/// The two vertices of the rail have identical coverage. The join goes
/// from the second vertex to the opposite side. At half coverage on the
/// open interior, the weight of the first vertex is j / gcd(dx,dy).
pub(super) fn half(rail: Point, join: Point, weight: f32, inside: bool) -> Option<u8> {
    let quarters = |p: Point| [(4. * p.x) as i32, (4. * p.y) as i32];
    let [dx, dy] = quarters(rail);
    let [nx, ny] = quarters(join);
    let (w, h) = (dx.unsigned_abs() as usize, dy.unsigned_abs() as usize);
    if !(1..=LIMIT).contains(&w)
        || !(1..=LIMIT).contains(&h)
        || !(-4..=4).contains(&nx)
        || !(-4..=4).contains(&ny)
        || nx % 2 != 0
        || ny % 2 != 0
        || !matches!(nx * nx + ny * ny, 8 | 16 | 20)
    {
        return None;
    }
    let index = ((w - 1) * LIMIT + h - 1) * 2;
    let span = PROFILE[index];
    let sample = (f32::from(span) * weight).round() as usize;
    if sample == 0 || sample >= usize::from(span).div_ceil(2) {
        return None;
    }

    // The header gives the first row for this unsigned slope. Four
    // quadrants share it. Two bits per join distinguish the two rails.
    let signs = 2 * usize::from(dx < 0) + usize::from(dy < 0);
    let row = 4 * (usize::from(PROFILE[index + 1]) + sample - 1) + signs;
    let bit = 2 * ((nx / 2 + 2) * 5 + ny / 2 + 2) as usize + usize::from(inside);
    let round_down = PROFILE[HEADER + row * 8 + bit / 8] >> (bit % 8) & 1;
    Some(128 - round_down)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elongated_strips_use_only_valid_interior_midpoints() {
        let mut count = 0;
        let mut lower = 0;
        for major in 17..=48 {
            for minor in 1..=16 {
                let (mut g, mut h) = (major, minor);
                while h != 0 {
                    (g, h) = (h, g % h)
                }
                for v in 0..32 {
                    let p = |n: i32, negative: bool| n as f32 * if negative { -0.25 } else { 0.25 };
                    let (x, y) = if v & 16 > 0 {
                        (minor, major)
                    } else {
                        (major, minor)
                    };
                    let rail = Point::from_xy(p(x, v & 8 > 0), p(y, v & 4 > 0));
                    let n = p(4, v & 2 > 0);
                    let join = if v & 16 > 0 {
                        Point::from_xy(n, 0.)
                    } else {
                        Point::from_xy(0., n)
                    };
                    for j in 0..=g / 2 {
                        let result = long_half(rail, join, j as f32 / g as f32, v & 1 > 0);
                        if j == 0 || j * 2 == g {
                            assert_eq!(result, None);
                        } else {
                            assert!(matches!(result, Some(127 | 128)));
                            count += 1;
                            lower += usize::from(result == Some(127));
                        }
                    }
                }
            }
        }
        assert_eq!((count, lower), (7936, 1698));
    }

    #[test]
    fn shared_midpoint_profile_has_all_canonical_joins_and_both_rails() {
        let mut count = 0;
        let mut lower = 0;
        for dx in -REACH..=REACH {
            for dy in -REACH..=REACH {
                for [nx, ny] in JOINS {
                    let sign = (dx * ny - dy * nx).signum();
                    if sign == 0 {
                        continue;
                    }
                    for diagonal in [false, true] {
                        if diagonal && (dx % 2 != 0 || dy % 2 != 0) {
                            continue;
                        }
                        let (x, y) = if diagonal {
                            (-dx - nx, -dy - ny)
                        } else {
                            (nx, ny)
                        };
                        if y * sign > 0 || (y == 0 && x * sign <= 0) {
                            continue;
                        }
                        for inside in [false, true] {
                            let p = |x, y| Point::from_xy(x as f32 * 0.25, y as f32 * 0.25);
                            let byte = shared(p(dx, dy), p(nx, ny), diagonal, inside).unwrap();
                            assert!(matches!(byte, 127 | 128));
                            count += 1;
                            lower += usize::from(byte == 127);
                        }
                    }
                }
            }
        }
        assert_eq!((count, lower), (33_200, 4023));
        assert!(shared(Point::from_xy(6., 1.), Point::from_xy(1., 0.), false, true).is_none());
    }

    #[test]
    fn every_interior_sample_has_a_valid_byte_and_orientation() {
        let mut count = 0;
        let mut down = 0;
        for dx in -16_i32..=16 {
            for dy in -16_i32..=16 {
                if dx == 0 || dy == 0 {
                    continue;
                }
                let (mut a, mut b) = (dx.abs(), dy.abs());
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                for j in 1..=(a - 1) / 2 {
                    for nx in (-4..=4).step_by(2) {
                        for ny in (-4..=4).step_by(2) {
                            if !matches!(nx * nx + ny * ny, 8 | 16 | 20) || dx * ny == dy * nx {
                                continue;
                            }
                            let rail = Point::from_xy(dx as f32 / 4., dy as f32 / 4.);
                            let join = Point::from_xy(nx as f32 / 4., ny as f32 / 4.);
                            for inside in [true, false] {
                                let byte = half(rail, join, j as f32 / a as f32, inside).unwrap();
                                assert!(matches!(byte, 127 | 128));
                                count += 1;
                                down += usize::from(byte == 127);
                            }
                        }
                    }
                }
            }
        }
        assert_eq!((count, down), (13_056, 1_225));
    }

    #[test]
    fn endpoints_long_rails_and_axis_aligned_edges_use_the_analytic_fallback() {
        let p = Point::from_xy;
        assert_eq!(half(p(1., 1.), p(0., 1.), 0., false), None);
        assert_eq!(half(p(1., 1.), p(0., 1.), 0.5, true), None);
        assert_eq!(half(p(5., 1.), p(0., 1.), 0.25, true), None);
        assert_eq!(half(p(0., 1.), p(1., 0.), 0.25, false), None);
    }
}
