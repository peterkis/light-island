//! Analytic winding coverage for small SVG outlines. Integrate a pair of
//! edges in each row as a trapezoid, keeping 16 fractional X bits and
//! quarter-pixel vertical events. No scene or animation state is retained.
use super::{Blend, Brush, Point, Segment};
const ONE: i64 = 1 << 16;

#[derive(Clone, Copy)]
struct Edge {
    first: i32,
    end: i32,
    x: i64,
    slope: i64,
    inv: i64,
    winding: i32,
}

#[derive(Clone, Copy)]
struct Side {
    start: i64,
    end: i64,
    inv: i64,
    winding: i32,
}

pub(super) fn ratio(a: i64, b: i64) -> i64 {
    if b == 0 {
        return i32::MAX as i64;
    }
    if (8..1024).contains(&b.abs()) && a.abs() < 4096 {
        (a * ((ONE << 6) / b)) >> 6
    } else {
        (a * ONE) / b
    }
}

impl Edge {
    fn new(a: Point, b: Point, gradient: Option<i64>) -> Option<Self> {
        let (u, v, winding) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
        let first = (u.y * 4.).round() as i32;
        let end = (v.y * 4.).round() as i32;
        if first >= end {
            return None;
        }
        let x = (u.x * 65536.).floor() as i64;
        let dx = ((v.x * 65536.).floor() as i64 - x) >> 10;
        let dy = i64::from(end - first) * 16;
        let slope = gradient.unwrap_or_else(|| ratio(dx, dy));
        // A straight segment still has its original endpoint delta.
        // For a quadratic/cubic step the local slope was calculated before
        // adjusting the endpoint, so use its six fractional bits instead.
        let divisor = if gradient.is_some() {
            (slope >> 10).abs()
        } else {
            slope.abs()
        };
        let inv = if dx == 0 || slope == 0 {
            i64::from(i32::MAX)
        } else if (1..1024).contains(&divisor) {
            (ONE << 6) / divisor
        } else {
            ratio(dy, dx).abs()
        };
        Some(Self {
            first,
            end,
            x,
            slope,
            inv,
            winding,
        })
    }
}

fn cell_up(x: i64) -> i64 {
    (x + ONE - 1) >> 16
}
// Triangle area in a boundary cell. Keep the five-bit precision of
// short diagonal ramps and the full area for the last long-ramp cell.
fn ramp(a: i64, slope: i64, fine: bool) -> i64 {
    if fine {
        ((a * ((a * slope) >> 16)) >> 25) & 255
    } else {
        (((a >> 11) * (a >> 11) * (slope >> 11)) >> 8) & 255
    }
}

// The two edge wedges can overlap in a narrow span. Starting with a
// full strip and removing the outside areas handles both intersections.
fn strip(data: &mut [u8], base: i64, left: Side, right: Side, amount: i64, free: bool) {
    if left.start > right.start {
        return;
    }
    let (le, re) = if left.end > right.end {
        let x = (left.start.min(left.end).max(right.start.min(right.end))
            + left.start.max(left.end).min(right.start.max(right.end)))
            / 2;
        (x, x)
    } else {
        (left.end, right.end)
    };
    let (l, h) = (left.start.min(le), left.start.max(le));
    let (p, q) = (right.start.min(re), right.start.max(re));
    let a = l >> 16;
    let b = cell_up(q);
    let c = cell_up(h);
    let d = p >> 16;
    let partial = |v: i64| {
        if amount == 255 && free {
            v
        } else {
            (v * amount) >> 8
        }
    };
    // Coverage of a boundary wedge. Reflect the right edge about the
    // origin so one signed calculation handles both sides.
    let outside = |lo: i64, hi: i64, index: i64, inv: i64| {
        let start = lo >> 16;
        let end = cell_up(hi);
        let len = end - start;
        if len == 1 {
            if c > d {
                return (((lo + hi - 2 * start * ONE) >> 9) * amount) >> 8;
            }
            return amount - partial((2 * end * ONE - lo - hi) >> 9);
        }
        if index == start {
            return amount - ramp((start + 1) * ONE - lo, inv, false);
        }
        let last = hi - (end - 1) * ONE;
        if index + 1 == end {
            return ramp(last, inv, len > 2);
        }
        ((((last * inv) >> 16) + (end - 2 - index) * inv + (inv >> 1)) >> 8) & 255
    };
    for i in a.max(base)..b.min(base + data.len() as i64) {
        let value = if b - a == 1 {
            partial(((p + q - l - h) >> 9).min(255))
        } else {
            let lcut = if i < c { outside(l, h, i, left.inv) } else { 0 };
            let rcut = if i >= d {
                outside(-q, -p, -1 - i, right.inv)
            } else {
                0
            };
            amount - lcut - rcut
        };
        let pixel = &mut data[(i - base) as usize];
        *pixel = pixel.saturating_add(value.clamp(0, 255) as u8);
    }
}

fn can_cross(edges: &[Edge], positions: &[i64], y: i32) -> bool {
    let active = edges
        .iter()
        .zip(positions)
        .filter(|(e, _)| e.first <= y && y < e.end);
    let mut pairs = active;
    while let Some((a, &x)) = pairs.next() {
        for (b, &u) in pairs.clone() {
            let next_x = x + a.slope;
            let next_u = u + b.slope;
            if (x < u && next_x > next_u) || (u < x && next_u > next_x) {
                return true;
            }
        }
    }
    false
}

pub(super) fn paint(
    brush: &mut Brush<'_>,
    segments: &[Segment],
    offset: Point,
    check_crossings: bool,
) {
    let mut edges: Vec<_> = segments
        .iter()
        .filter_map(|&(a, b, g)| Edge::new(a, b, g))
        .collect();
    for edge in &mut edges {
        edge.first += (offset.y as i32) * 4;
        edge.end += (offset.y as i32) * 4;
        edge.x += offset.x as i64 * ONE;
    }
    let Some(first) = edges.iter().map(|e| e.first).min() else {
        return;
    };
    let bottom = edges.iter().map(|e| e.end).max().unwrap_or(0);
    let width = brush.dst.width();
    let min = segments
        .iter()
        .map(|v| v.0.x.min(v.1.x) + offset.x)
        .fold(width as f32, f32::min)
        .floor() as usize;
    let max = (segments
        .iter()
        .map(|v| v.0.x.max(v.1.x) + offset.x)
        .fold(0., f32::max)
        .ceil() as usize)
        .min(width as usize);
    if min >= max {
        return;
    }
    // The small-mask path keeps all coverage levels. Once an aligned
    // 8-bit mask no longer fits the compact buffer the run compositor
    // snaps both tails to solid spans, including at circular extrema.
    let span = max - min;
    let height = ((bottom + 3).div_euclid(4) - first.div_euclid(4)).max(0) as usize;
    let runs = span > 32 || span.next_multiple_of(4) * height > 1024;
    let mut line = vec![0u8; span];
    let mut active = Vec::with_capacity(8);
    // Maintain a separate X for each segment. Incremental fixed point
    // stepping keeps adjacent strips continuous through a shared corner.
    let mut xpos: Vec<_> = edges
        .iter()
        .map(|e| e.x + ((e.slope * i64::from((-e.first).max(0))) >> 2))
        .collect();
    for row in (first / 4).max(0)..((bottom + 3) / 4).min(brush.dst.height() as i32) {
        line.fill(0);
        let mut accumulated = false;
        let mut y = (row * 4).max(first);
        let stop = (row + 1) * 4;
        while y < stop {
            let mut end = stop;
            for e in &edges {
                if e.first > y {
                    end = end.min(e.first)
                } else if e.end > y {
                    end = end.min(e.end)
                }
            }
            // If the left-to-right ordering can reverse within one pixel,
            // integrate a quarter row first. A sharp inner join otherwise
            // contributes its coverage to both of the adjacent wedges.
            if end - y > 1 && check_crossings && can_cross(&edges, &xpos, y) {
                end = y + 1;
            }
            if end - y == 3 {
                end = y + 1;
            }
            let alpha = i64::from((end - y) * 255 + 2) / 4;
            active.clear();
            for (e, x) in edges.iter().zip(&mut xpos) {
                if e.first <= y && e.end > y {
                    let start = *x;
                    *x += (e.slope * i64::from(end - y)) >> 2;
                    active.push(Side {
                        start,
                        end: *x,
                        inv: e.inv,
                        winding: e.winding,
                    });
                }
            }
            active.sort_unstable_by_key(|s| (s.start, s.end));
            let mut left = None;
            let mut winding = 0;
            for (i, &s) in active.iter().enumerate() {
                if winding == 0 {
                    left = Some(s);
                }
                winding += s.winding;
                if winding == 0 {
                    if let Some(l) = left.take() {
                        let separated = i < 3
                            || cell_up(active[i - 2].start.max(active[i - 2].end))
                                <= (l.start.min(l.end) >> 16);
                        let separated = separated
                            && (i + 1 == active.len()
                                || s.end + ONE + (active[i + 1].end - active[i + 1].start).abs()
                                    < active[i + 1].start);
                        accumulated |= alpha < 255 || !separated;
                        strip(&mut line, min as i64, l, s, alpha, separated);
                    }
                }
            }
            y = end;
        }
        for (i, &a) in line.iter().enumerate() {
            let a = match (accumulated && runs, a) {
                (true, 0..=7) => 0,
                (true, 248..=255) => 255,
                _ => a,
            };
            if a > 0 {
                brush.blend(min + i, row as usize, a as f32 / 255., Blend::Unorm8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Color, Pixmap, Transform};
    #[test]
    fn straight_and_subdivided_edges_preserve_their_inverse_slope_precision() {
        let a = Point::zero();
        let b = Point::from_xy(219. / 64., 3.5);
        let line = Edge::new(a, b, None).unwrap();
        let arc = Edge::new(a, b, Some(line.slope)).unwrap();
        assert_eq!(line.inv, ratio(224, 219));
        assert_eq!(line.inv >> 11, 32);
        assert_eq!(arc.inv >> 11, 33);
        assert_eq!(Edge::new(b, a, None).unwrap().inv, line.inv);
    }

    #[test]
    fn intersecting_inner_edges_request_subdivision_only_while_active() {
        let p = Point::from_xy;
        let a = Edge::new(p(3., 1.), p(6., 3.), None).unwrap();
        let b = Edge::new(p(5., 1.), p(2., 3.), None).unwrap();
        assert!(can_cross(&[a, b], &[a.x, b.x], 4));
        assert!(can_cross(&[b, a], &[b.x, a.x], 4));
        assert!(!can_cross(&[a, b], &[a.x, b.x], 12));
        assert!(!can_cross(&[a, b], &[b.x, a.x], 4));
    }
    #[test]
    fn crossing_contours_obey_nonzero_winding_and_clip_to_the_surface() {
        let mut image = Pixmap::new(12, 12).unwrap();
        let p = Point::from_xy;
        let outer = [p(-2., 1.), p(10., 1.), p(10., 10.), p(-2., 10.)];
        let inner = [p(3., 3.), p(3., 7.), p(7., 7.), p(7., 3.)];
        let mut segments = vec![];
        for poly in [outer, inner] {
            for i in 0..4 {
                segments.push((poly[i], poly[(i + 1) % 4], None));
            }
        }
        let mut brush = Brush::new(
            &mut image,
            None,
            Transform::identity(),
            Color::WHITE,
            (0, 0),
        );
        paint(&mut brush, &segments, Point::zero(), true);
        for y in 0..12 {
            for x in 0..12 {
                let solid =
                    (1..10).contains(&y) && x < 10 && !((3..7).contains(&x) && (3..7).contains(&y));
                assert_eq!(
                    image.pixel(x, y).unwrap().alpha(),
                    if solid { 255 } else { 0 }
                );
            }
        }
    }
}
