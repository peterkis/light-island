//! Subdivide at vertical extrema first. A winding edge has to advance in
//! one direction on the scan grid. Preserve its subpixel X intercept when
//! moving from one quarter-row segment to the next.
use super::{integrate, mul, Point};

/// Endpoints and an optional 16.16 device-space slope. Direct line
/// segments have no precomputed slope.
pub(super) type Segment = (Point, Point, Option<i64>);
pub(super) fn quant(point: Point) -> Point {
    Point::from_xy(
        (point.x * 256.).trunc() / 256.,
        (point.y * 256.).trunc() / 256.,
    )
}
fn ygrid(y: f32) -> f32 {
    (y * 4. + 0.5).floor() / 4.
}
fn segments(x: i64, y: i64, cubic: bool) -> usize {
    let (x, y) = (x.unsigned_abs(), y.unsigned_abs());
    let error = (x.max(y) + (x.min(y) >> 1) + 16) >> 5;
    let log = error.checked_ilog2().map_or(0, |b| b.div_ceil(2));
    1 << (log + u32::from(cubic)).clamp(1, 6)
}

pub(super) fn quadratic(edges: &mut Vec<Segment>, a: Point, b: Point, c: Point) {
    // Split a local Y maximum or minimum into two monotone branches.
    let denom = (a.y - b.y) + (c.y - b.y);
    if b.y < a.y.min(c.y) || b.y > a.y.max(c.y) {
        let t = (a.y - b.y) / denom;
        if t > 0.00001 && t < 0.99999 {
            let mut u = a + mul(b - a, t);
            let mut v = b + mul(c - b, t);
            let p = u + mul(v - u, t);
            u.y = p.y;
            v.y = p.y;
            quad_span(edges, a, u, p);
            quad_span(edges, p, v, c);
            return;
        }
    }
    quad_span(edges, a, b, c);
}

fn quad_span(edges: &mut Vec<Segment>, a: Point, b: Point, c: Point) {
    let reverse = a.y > c.y;
    let [a, b, c] = if reverse { [c, b, a] } else { [a, b, c] }.map(quant);
    let delta = mul(b, 2.) - a - c;
    let n = segments(
        (delta.x * 64.).floor() as i64,
        (delta.y * 64.).floor() as i64,
        false,
    );
    let last = ygrid(c.y);
    let mut p = Point::from_xy(a.x, ygrid(a.y));
    if p.y >= last {
        return;
    }
    // The hinted row and the point on the mathematical curve can
    // differ. Snap steep segments to a device row, keeping the tangent
    // slope that was calculated before the Y adjustment.
    let mut prev = p;
    for j in 1..=n {
        let t = j as f32 / n as f32;
        let q = Point::from_xy(a.x, ygrid(a.y)) + mul(b - a, 2. * t) - mul(delta, t * t);
        let mut next = Point::from_xy(q.x, ygrid(q.y).min(last));
        let mut gradient = None;
        if j == n {
            next = Point::from_xy(c.x, last)
        } else if q.y - prev.y >= 2. && (q.y - prev.y) * 64. > (q.x - prev.x).abs() {
            next.y = (q.y + 0.5).floor().min(last);
            let dy = ((q.y - p.y) * 64.).floor() as i64;
            let dx = ((q.x - p.x) * 64.).floor() as i64;
            if dy != 0 {
                let slope = integrate::ratio(dx, dy);
                gradient = Some(slope);
                next.x = q.x + (next.y - q.y) * slope as f32 / 65536.;
            }
        }
        prev = q;
        if next.y > p.y {
            let dx = ((next.x - p.x) * 64.).floor() as i64;
            let dy = ((next.y - p.y) * 64.).floor() as i64;
            let slope = gradient.unwrap_or_else(|| integrate::ratio(dx, dy));
            edges.push(if reverse {
                (next, p, Some(slope))
            } else {
                (p, next, Some(slope))
            });
            next.x = p.x + (((slope * dy) >> 6) as f32 / 65536.);
            // A subsegment that covered no quarter-rows does not advance
            // the starting X of the next visible edge. This keeps a round
            // cap continuous through the horizontal extremum.
            p = next;
        }
    }
}

pub(super) fn flatten(edges: &mut Vec<Segment>, a: Point, b: Point, c: Point, d: Point, depth: u8) {
    // The derivative of a cubic is quadratic, so there can be at most
    // two internal turns. Restrict roots to the open interval.
    let v0 = b.y - a.y;
    let v1 = c.y - b.y;
    let v2 = d.y - c.y;
    let u = v0 - 2. * v1 + v2;
    let v = v1 - v0;
    let s = v * v - u * v0;
    if s >= 0. && depth < 2 {
        let roots = if u.abs() < 1e-8 {
            [-v0 / (2. * v), 0.]
        } else {
            [(-v - s.sqrt()) / u, (-v + s.sqrt()) / u]
        };
        if let Some(t) = roots
            .into_iter()
            .filter(|&t| t > 1e-5 && t < 0.99999)
            .min_by(f32::total_cmp)
        {
            let ab = a + mul(b - a, t);
            let bc = b + mul(c - b, t);
            let cd = c + mul(d - c, t);
            let mut abc = ab + mul(bc - ab, t);
            let mut bcd = bc + mul(cd - bc, t);
            let p = abc + mul(bcd - abc, t);
            abc.y = p.y;
            bcd.y = p.y;
            cubic_span(edges, [a, ab, abc, p]);
            flatten(edges, p, bcd, cd, d, depth + 1);
            return;
        }
    }
    cubic_span(edges, [a, b, c, d]);
}

fn cubic_span(edges: &mut Vec<Segment>, mut pts: [Point; 4]) {
    let reverse = pts[0].y > pts[3].y;
    if reverse {
        pts.reverse()
    }
    let [a, b, c, d] = pts.map(quant);
    // Estimate curvature from the two control points and the samples at
    // one and two thirds. Use a dyadic grid to bound the subdivision.
    let bound = |q: [f32; 4]| {
        let [a, b, c, d] = q.map(|v| (v * 256.) as i64);
        let err = |p: i64| ((p * 19) >> 9).abs();
        err(8 * a - 15 * b + 6 * c + d).max(err(a + 6 * b - 15 * c + 8 * d))
    };
    let n = segments(
        bound([a.x, b.x, c.x, d.x]),
        bound([a.y, b.y, c.y, d.y]),
        true,
    );
    let last = ygrid(d.y);
    let mut p = Point::from_xy(a.x, ygrid(a.y));
    if p.y >= last {
        return;
    }
    for j in 1..=n {
        let t = j as f32 / n as f32;
        let v = 1. - t;
        let mut q =
            mul(a, v * v * v) + mul(b, 3. * v * v * t) + mul(c, 3. * v * t * t) + mul(d, t * t * t);
        q.y = ygrid(q.y + ygrid(a.y) - a.y).clamp(p.y, last);
        if j == n {
            q = Point::from_xy(d.x, last)
        }
        if q.y > p.y {
            let dx = ((q.x - p.x) * 64.).floor() as i64;
            let dy = ((q.y - p.y) * 64.).floor() as i64;
            let slope = dx * 65536 / dy;
            edges.push(if reverse {
                (q, p, Some(slope))
            } else {
                (p, q, Some(slope))
            });
        }
        p = q;
    }
}
