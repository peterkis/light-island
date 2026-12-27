//! The bridge and hit region share a contour, in client DIPs.
//! Work along the line joining the nearest two circular cross-sections
//! of the capsules. The tapered smooth union has two real roots after
//! separation, letting the two tips retreat without an invisible hit line.
use super::{centre, distance, Point, Rect};

struct Axis {
    start: Point,
    end: Point,
    first: f64,
    second: f64,
}

fn axis(a: Rect, b: Rect) -> Axis {
    let first = a.h.min(a.w) * 0.5;
    let second = b.h.min(b.w) * 0.5;
    let left = (a.x + first).max(b.x + second);
    let right = (a.x + a.w - first).min(b.x + b.w - second);
    let middle = (left + right) * 0.5;
    let project = |r: Rect, radius: f64| {
        let x = r.x + radius;
        (middle.clamp(x, (r.x + r.w - radius).max(x)), centre(r).1)
    };
    Axis {
        start: project(a, first),
        end: project(b, second),
        first,
        second,
    }
}

pub(super) fn gap(a: Rect, b: Rect) -> f64 {
    let line = axis(a, b);
    distance(line.start, line.end) - line.first - line.second
}

fn cap_distance(p: Point, r: Rect, radius: f64) -> f64 {
    let (x, y) = centre(r);
    let dx = ((p.0 - x).abs() - (r.w / 2. - radius)).max(0.);
    dx.hypot(p.1 - y) - radius
}

// Start on a disc known to be inside the capsule. Follow the ray until
// it reaches the actual capsule edge, including flat sides and end caps.
fn extent(r: Rect, radius: f64, n: f64, ray: impl Fn(f64) -> Point) -> f64 {
    let mut near = (radius * radius - n * n).max(0.).sqrt();
    if cap_distance(ray(near), r, radius) >= -0.002 {
        return near;
    }
    let mut far = radius + 32.;
    for _ in 0..13 {
        let mid = (near + far) * 0.5;
        if cap_distance(ray(mid), r, radius) < 0. {
            near = mid;
        } else {
            far = mid;
        }
    }
    near
}

pub(super) fn contours(a: Rect, b: Rect, tension: f64) -> Vec<Vec<[f64; 2]>> {
    let Axis {
        start,
        end,
        first,
        second,
    } = axis(a, b);
    let len = distance(start, end);
    if tension < 0.04 || len < 0.5 || len - first - second >= tension {
        return Vec::new();
    }
    let (dx, dy) = ((end.0 - start.0) / len, (end.1 - start.1) / len);
    let point = |t: f64, n: f64| (start.0 + t * dx - n * dy, start.1 + t * dy + n * dx);
    let vertex = |t, n| {
        let p = point(t, n);
        [p.0, p.1.max(0.)]
    };
    const ROWS: usize = 128;
    let mut edges = [Vec::new(), Vec::new()];
    let mut roots = [Vec::new(), Vec::new()];
    let mut nonempty = false;
    for i in 0..=ROWS {
        let u = 2. * i as f64 / ROWS as f64 - 1.;
        let n = u * first.min(second) * 0.997;
        let l = extent(a, first, n, |t| point(t, n));
        let r = len - extent(b, second, n, |t| point(len - t, n));
        let width = r - l;
        // The on-axis zeroes of smooth_min give the depth of each tip.
        // Taper that displacement with an elliptical fillet. Even two
        // parallel edges meet the waist tangentially, without straight
        // connector walls. A small overlap covers antialiasing at the join.
        let step = if width <= 0. || width >= tension {
            0.
        } else {
            let neck = 0.50 * (1. - 2. * width / tension).max(0.).sqrt();
            let lateral = ((u.abs() - neck) / (1. - neck)).max(0.);
            let taper = 1. - (lateral * (2. - lateral)).sqrt();
            let depth = if width * 2. <= tension {
                width * 0.5 + (neck * 6.).min(0.7).min(width * 0.5)
            } else {
                (width - (tension * (2. * width - tension)).sqrt()) * 0.5
            };
            depth * taper
        };
        nonempty |= step > 0.005;
        edges[0].push(vertex(l + step, n));
        edges[1].push(vertex(r - step, n));
        roots[0].push(vertex(l - 1., n));
        roots[1].push(vertex(r + 1., n));
    }
    if !nonempty {
        return Vec::new();
    }
    for (tip, root) in edges.iter_mut().zip(roots) {
        tip.extend(root.into_iter().rev());
    }
    edges.into()
}

pub(super) fn capsule(r: Rect) -> Vec<[f64; 2]> {
    let radius = r.h.min(r.w) * 0.5;
    let mut points = Vec::with_capacity(66);
    for side in [1., -1.] {
        let x = centre(r).0 + side * (r.w * 0.5 - radius);
        for i in 0..=32 {
            let angle = std::f64::consts::PI * (i as f64 / 32. - 0.5);
            points.push([
                x + side * radius * angle.cos(),
                centre(r).1 + side * radius * angle.sin(),
            ]);
        }
    }
    points
}
