//! The original SVG owns a local, pixel-aligned viewport. Flexbox placement,
//! viewBox fitting and the final gesture transform happen in different spaces.
//! Keep the shell separate from the content transform and native input fringe.
use crate::motion::{Paths, Shape};
use tiny_skia::{FillRule, Paint, Path, PathSegment, Pixmap, Point, Stroke, Transform};
mod coverage;

/// Resolve the Minimal button's CSS radius before snapping its border box.
/// The incoming bounds are in physical pixels, local to the active layer.
pub fn satellite(dst: &mut Pixmap, x: f64, y: f64, diameter: f64, opacity: f64) {
    let (left, top) = (x.round(), y.round());
    let (right, bottom) = ((x + diameter).round(), (y + diameter).round());
    let (width, height) = (right - left, bottom - top);
    let r = diameter.min(width).min(height) * 0.5;
    if r <= 0. || opacity <= 0. {
        return;
    }
    let circle = width == height && 2. * r == width;
    let alpha = (opacity.clamp(0., 1.) * 255.).round() as u16;
    let (w, h) = (dst.width() as usize, dst.height() as usize);
    for row in top as usize..(bottom as usize).min(h) {
        let py = row as f64 + 0.5;
        let dy = (top + r - py).max(py - bottom + r).max(0.);
        for col in left as usize..(right as usize).min(w) {
            let px = col as f64 + 0.5;
            let dx = (left + r - px).max(px - right + r).max(0.);
            let coverage = if circle {
                circle_coverage(r, dx, dy)
            } else {
                (r + 0.5 - dx.hypot(dy)).clamp(0., 1.)
            };
            let a = ((coverage * 255.).round() as u16 * alpha + 127) / 255;
            let start = (row * w + col) * 4;
            black_over(&mut dst.data_mut()[start..start + 4], a);
        }
    }
}

/// A filled GPU circle interpolates its coordinates over a bounding
/// octagon. The vertex positions use a 1/256-pixel grid; the interpolated
/// radius retains full precision. This matters at half-alpha pixels.
pub(crate) fn circle_coverage(radius: f64, dx: f64, dy: f64) -> f64 {
    let r = radius + 0.5;
    let k = std::f64::consts::SQRT_2 - 1.;
    let q = (k * r * 256.).round() / 256.;
    let (major, minor) = (dx.abs().max(dy.abs()), dx.abs().min(dy.abs()));
    let distance = if minor * r <= major * q {
        major.hypot(minor * (k * r) / q)
    } else {
        let sum = (major + minor) * r * (1. + k) / (r + q);
        let diff = (major - minor) * r * (1. - k) / (r - q);
        (sum + diff).hypot(sum - diff) * 0.5
    };
    (r - distance).clamp(0., 1.)
}

fn viewport(shape: &Shape, x: f64, y: f64, dpi: f64) -> Transform {
    // SVG lengths are floats. Keeping extra precision while fitting the
    // viewBox can otherwise move a whole scan line at quarter-pixel ties.
    let layout = |v: f32| (64. * v).floor() / 64.;
    let w = (shape.width + 2. * shape.ear) as f32;
    let h = shape.height as f32;
    let ear = shape.ear as f32;
    let (css_w, css_h) = (layout(w), layout(h));
    // SVG preserveAspectRatio defaults to xMidYMid meet. Applying w and h
    // independently changes fractional ear and bottom curve coverage.
    let scale = (css_w / w).min(css_h / h);
    let left = ((x - shape.shift - f64::from(layout(ear))) * dpi).round();
    let k = dpi as f32 * scale;
    let tx = (left + dpi * shape.shift) as f32 + ear * k + dpi as f32 * (css_w - w * scale) * 0.5;
    let ty = (dpi * y) as f32 + dpi as f32 * (css_h - h * scale) * 0.5;
    Transform::from_row(k, 0., 0., k, tx, ty)
}

#[cfg(test)]
fn paint(dst: &mut Pixmap, shape: &Shape, paths: &Paths, x: f64, y: f64, dpi: f64, rim: bool) {
    paint_shell(dst, shape, paths, (x, y), dpi, rim, None);
}

pub fn paint_shell(
    dst: &mut Pixmap,
    shape: &Shape,
    paths: &Paths,
    (x, y): (f64, f64),
    dpi: f64,
    rim: bool,
    spans: Option<&mut Vec<[u16; 2]>>,
) {
    let matrix = viewport(shape, x, y, dpi);
    let black = Paint::default();
    if !fill_shell(dst, &paths.body, matrix, spans) {
        dst.fill_path(&paths.body, &black, FillRule::Winding, matrix, None);
    }
    if rim && (0.0..=2.).contains(&dpi) {
        // Hairline coverage is quantized to a byte before applying the
        // authored white opacity. Wider strokes use the normal path stroker.
        let alpha = (127.5 * dpi).round() as f32 * 20. / 255.;
        Rim { dst, alpha }.draw(&paths.rim, matrix);
    } else if rim {
        let mut paint = Paint::default();
        paint.set_color_rgba8(255, 255, 255, 20);
        let stroke = Stroke {
            width: 0.5,
            ..Default::default()
        };
        dst.stroke_path(&paths.rim, &paint, &stroke, matrix, None);
    }
    if let Some(neck) = &paths.neck {
        bridge(dst, neck, matrix);
    }
}

fn black_over(pixel: &mut [u8], alpha: u16) {
    for v in pixel.iter_mut() {
        *v = ((*v as u16 * (255 - alpha) + 127) / 255) as u8;
    }
    pixel[3] += alpha as u8;
}

// The small neck is a separate SVG path. Its upper and lower cubics
// meet their vertical extrema at t=1/2. Split there before projecting the
// monotone halves onto the quarter-pixel scan grid.
fn bridge_edges(path: &Path, m: Transform) -> Vec<(Point, Point)> {
    let project = |p: Point| {
        let map = |v: f32| (256. * v).floor() / 256.;
        Point::from_xy(map(p.x * m.sx + m.tx), map(p.y * m.sy + m.ty))
    };
    let snap_y = |mut p: Point| {
        p.y = (4. * p.y).round() / 4.;
        p
    };
    let mut edges = Vec::with_capacity(34);
    let mut pen = Point::zero();
    let mut start = pen;
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                pen = project(p);
                start = pen;
            }
            PathSegment::LineTo(p) => {
                let next = project(p);
                edges.push((snap_y(pen), snap_y(next)));
                pen = next;
            }
            PathSegment::CubicTo(a, b, end) => {
                let (a, b, end) = (project(a), project(b), project(end));
                let midpoint = |p, q| times(p + q, 0.5);
                let (p, q, r) = (midpoint(pen, a), midpoint(a, b), midpoint(b, end));
                let (s, t) = (midpoint(p, q), midpoint(q, r));
                let half = midpoint(s, t);
                for [mut u, mut a, mut b, mut v] in [[pen, p, s, half], [half, t, r, end]] {
                    let reverse = u.y > v.y;
                    if reverse {
                        std::mem::swap(&mut u, &mut v);
                        std::mem::swap(&mut a, &mut b);
                    }
                    let at = |x: f32| {
                        let y = 1. - x;
                        times(u, y * y * y)
                            + times(a, 3. * y * y * x)
                            + times(b, 3. * y * x * x)
                            + times(v, x * x * x)
                    };
                    let deviation =
                        |d: Point| d.x.abs().max(d.y.abs()) + 0.5 * d.x.abs().min(d.y.abs());
                    let error = deviation(at(1. / 3.) - a).max(deviation(at(2. / 3.) - b));
                    let steps = if (8. * error).round() < 8. { 4 } else { 8 };
                    let mut prev = snap_y(u);
                    let offset = prev.y - u.y;
                    for i in 1..=steps {
                        let mut point = at(i as f32 / steps as f32);
                        if i < steps {
                            point.y += offset;
                        }
                        let next = snap_y(point);
                        if next.y != prev.y {
                            edges.push(if reverse { (next, prev) } else { (prev, next) });
                        }
                        prev = next;
                    }
                }
                pen = end;
            }
            PathSegment::Close => edges.push((snap_y(pen), snap_y(start))),
            PathSegment::QuadTo(..) => {}
        }
    }
    edges
}

// Integrate the signed areas of the two lobes independently. A single
// filled span would paint straight across the gap above and below the waist.
fn bridge(dst: &mut Pixmap, path: &Path, m: Transform) {
    let edges = bridge_edges(path, m);
    let (width, height) = (dst.width() as usize, dst.height() as usize);
    let bounds = path.bounds();
    let left = (m.tx + m.sx * bounds.left()).floor() as usize;
    let right = ((m.tx + m.sx * bounds.right()).ceil() as usize).min(width);
    let top = (m.ty + m.sy * bounds.top()).floor() as usize;
    let bottom = ((m.ty + m.sy * bounds.bottom()).ceil() as usize).min(height);
    for y in top..bottom {
        for x in left..right {
            let mut coverage = 0.;
            for &(a, b) in &edges {
                let low = a.y.min(b.y).max(y as f32);
                let high = a.y.max(b.y).min(y as f32 + 1.);
                if low >= high {
                    continue;
                }
                let at = |y: f32| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                let (p, q) = (at(low), at(high));
                let (l, r) = (p.min(q), p.max(q));
                let area = |z: f32| {
                    if z <= l {
                        0.
                    } else if z >= r {
                        z - (l + r) * 0.5
                    } else {
                        (z - l).powi(2) * 0.5 / (r - l)
                    }
                };
                coverage +=
                    (high - low) * (a.y - b.y).signum() * (area(x as f32 + 1.) - area(x as f32));
            }
            let index = (y * width + x) * 4;
            let alpha = (coverage.clamp(0., 1.) * 255.).round() as u16;
            let pixel = &mut dst.data_mut()[index..index + 4];
            black_over(pixel, alpha);
        }
    }
}

// The reference on Windows GPU rasterization uses a one-pixel coverage
// ramp around a quarter-pixel tessellation. First bound subdivision using
// Wang's formula for a cubic, with 1/4 physical pixel as the error budget.
fn depth([a, b, c, d]: [Point; 4]) -> u8 {
    let second = |p: Point, q: Point, r: Point| {
        (p.x - 2. * q.x + r.x).powi(2) + (p.y - 2. * q.y + r.y).powi(2)
    };
    let bound = 9. * second(a, b, c).max(second(b, c, d));
    let mut segments4 = 1.;
    let mut depth = 0;
    while segments4 < bound && depth < 7 {
        segments4 *= 16.;
        depth += 1;
    }
    depth
}

fn snap(p: Point) -> Point {
    Point::from_xy((p.x * 4.).round() * 0.25, (p.y * 4.).round() * 0.25)
}

fn flatten(points: &mut Vec<Point>, [a, b, c, d]: [Point; 4], remaining: u8) {
    let (dx, dy) = (d.x - a.x, d.y - a.y);
    let distance = |p: Point| ((p.x - a.x) * dy - (p.y - a.y) * dx).abs();
    if remaining == 0 || distance(b).max(distance(c)).powi(2) < 0.0625 * (dx * dx + dy * dy) {
        points.push(snap(d));
        return;
    }
    let midpoint = |p: Point, q: Point| Point::from_xy((p.x + q.x) * 0.5, (p.y + q.y) * 0.5);
    let (ab, bc, cd) = (midpoint(a, b), midpoint(b, c), midpoint(c, d));
    let (left, right) = (midpoint(ab, bc), midpoint(bc, cd));
    let mid = midpoint(left, right);
    flatten(points, [a, ab, left, mid], remaining - 1);
    flatten(points, [mid, right, cd, d], remaining - 1);
}

fn contour(path: &Path, transform: Transform) -> Option<Vec<Point>> {
    let map = |p: Point| {
        Point::from_xy(
            transform.tx + p.x * transform.sx,
            transform.ty + p.y * transform.sy,
        )
    };
    let mut points = Vec::with_capacity(48);
    let mut pen = Point::zero();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) | PathSegment::LineTo(p) => {
                pen = map(p);
                points.push(snap(pen));
            }
            PathSegment::CubicTo(a, b, c) => {
                let curve = [pen, map(a), map(b), map(c)];
                flatten(&mut points, curve, depth(curve));
                pen = curve[3];
            }
            PathSegment::Close => {}
            PathSegment::QuadTo(..) => return None,
        }
    }
    points.dedup();
    if points.first() == points.last() {
        points.pop();
    }
    // The stroke of a subpixel cusp would fold back on itself. Collapse
    // that vertex before building the inset and outset contours.
    while points.len() >= 3 {
        let n = points.len();
        let Some(i) = (0..n).find(|&i| {
            let u = points[i] - points[(i + n - 1) % n];
            let v = points[(i + 1) % n] - points[i];
            let cross = u.x * v.y - u.y * v.x;
            dot(u, v) < 0. && cross * cross <= 0.0625 * dot(u, u).max(dot(v, v))
        }) else {
            break;
        };
        points.remove(i);
    }
    (points.len() >= 3).then_some(points)
}

#[derive(Clone, Copy)]
struct Band {
    outer: Point,
    inner: Point,
}

fn times(p: Point, k: f32) -> Point {
    Point::from_xy(p.x * k, p.y * k)
}
fn dot(a: Point, b: Point) -> f32 {
    a.x * b.x + a.y * b.y
}
fn unit(p: Point) -> Point {
    times(p, 1. / dot(p, p).sqrt())
}

// For the clockwise shell, adjacent inward unit normals determine the
// intersections of each pair of parallel lines displaced by half a pixel.
fn border(points: &[Point]) -> Option<Vec<Band>> {
    let n = points.len();
    let mut band = Vec::with_capacity(n + 2);
    let normal = |a: Point, b: Point| unit(Point::from_xy(a.y - b.y, b.x - a.x));
    for (i, &p) in points.iter().enumerate() {
        let (prev, next) = (points[(i + n - 1) % n], points[(i + 1) % n]);
        let (a, b) = (normal(prev, p), normal(p, next));
        let cos = dot(a, b);
        if cos > 0.999999 {
            continue;
        }
        if cos <= -0.999999 {
            return None;
        }
        let delta = times(a + b, 0.5 / (1. + cos));
        let mut inner = snap(p + delta);
        if cos < -0.97 {
            // At an acute ear, clip the miter on both sides. The inner tip
            // cannot pass the perpendicular through either neighboring vertex.
            let axis = unit(inner - p);
            let limit = |q: Point| dot(q - p, q - p) / dot(axis, q - p);
            let length = (0.5 / (0.5 + 0.5 * cos).sqrt())
                .min(limit(prev))
                .min(limit(next));
            if !length.is_finite() || length <= 0. {
                return None;
            }
            inner = snap(p + times(axis, length));
            for normal in [a, b] {
                let outer = snap(p - times(normal + axis, 0.5 / (1. + dot(normal, axis))));
                band.push(Band { outer, inner });
            }
        } else {
            band.push(Band {
                outer: snap(p - delta),
                inner,
            });
        }
    }
    (band.len() >= 3).then_some(band)
}

// A connected black interval per scanline. The GPU fills its opaque
// interior below the colored ink. Keep both sides of each join and the
// first/last scanlines in the same raster as the edge-coverage triangles.
fn interior(dst: &mut Pixmap, band: &[Band], mut spans: Option<&mut Vec<[u16; 2]>>) {
    let width = dst.width() as usize;
    let bottom = band.iter().map(|v| v.inner.y).fold(0., f32::max);
    let top = band.iter().map(|v| v.inner.y).fold(bottom, f32::min);
    for (j, row) in dst
        .data_mut()
        .chunks_exact_mut(4 * width)
        .take(bottom.ceil() as usize)
        .enumerate()
    {
        let y = j as f32 + 0.5;
        let (mut left, mut right) = (width as f32, 0f32);
        for k in 0..band.len() {
            let a = band[k].inner;
            let b = band[(k + 1) % band.len()].inner;
            if y >= a.y.min(b.y) && y < a.y.max(b.y) {
                let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                left = left.min(x);
                right = right.max(x);
            }
        }
        let column = |x: f32| ((x - 0.5).ceil() as usize).min(width);
        let (l, r) = (column(left), column(right));
        if let Some(rows) = spans.as_mut() {
            if r > l + 4 && y >= top + 1. && y < bottom - 1. {
                rows.push([(l + 2) as u16, (r - 2) as u16]);
                for k in [l, l + 1, r - 2, r - 1] {
                    row[k * 4 + 3] = 255;
                }
                continue;
            }
            rows.push([0, 0]);
        }
        for k in l..r {
            row[k * 4 + 3] = 255;
        }
    }
}

fn raster_triangle(
    dst: &mut Pixmap,
    [a, b, c]: [Point; 3],
    coverage: impl Fn(f32, [f32; 3]) -> Option<u8>,
) {
    let cross =
        |u: Point, v: Point, p: Point| (v.x - u.x) * (p.y - u.y) - (v.y - u.y) * (p.x - u.x);
    let area = cross(a, b, c);
    if area == 0. {
        return;
    }
    let (w, h) = (dst.width() as usize, dst.height() as usize);
    let min = |u: f32, v: f32, w: f32| u.min(v).min(w).floor() as usize;
    let max = |u: f32, v: f32, w: f32| u.max(v).max(w).ceil() as usize;
    for y in min(a.y, b.y, c.y)..max(a.y, b.y, c.y).min(h) {
        for x in min(a.x, b.x, c.x)..max(a.x, b.x, c.x).min(w) {
            let p = Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
            let (ab, bc, ca) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
            if ab * area < 0. || bc * area < 0. || ca * area < 0. {
                continue;
            }
            if let Some(alpha) = coverage(area, [ab, bc, ca]) {
                dst.data_mut()[(y * w + x) * 4 + 3] = alpha;
            }
        }
    }
}

fn triangle(dst: &mut Pixmap, a: Point, b: Point, c: Point, inside: bool) {
    raster_triangle(dst, [a, b, c], |area, [ab, bc, ca]| {
        let total = (area.abs() * 16.) as u64;
        // a and b are on the same rail. The third barycentric weight
        // alone gives coverage. Use integer sixteenths of a pixel squared
        // so an exact half-way value can be resolved consistently.
        let rising = |u: Point, v: Point| (u.x - v.x) * (u.y - v.y) < 0.;
        let mut opaque = ((ab.abs() * 16.) as u64).min(total);
        if inside {
            opaque = total - opaque;
        }
        let half = 2 * opaque == total;
        // A common ramp between two triangles has one owner. Only
        // exact byte ties need the hardware interpolation rule. Other
        // samples, especially clipped miters, keep their full area.
        if (bc == 0. || ca == 0.) && ab != 0. && ab != area {
            if !half {
                return Some(((opaque * 510 + total - 1) / (2 * total)) as u8);
            }
            if bc == 0. && (b.x == c.x || b.y == c.y) {
                return Some(128);
            }
            if let Some(value) = coverage::shared(b - a, c - b, ca == 0., inside) {
                let edge = if bc == 0. { c - b } else { a - c };
                let d = times(edge, area.signum());
                return (d.y < 0. || d.y == 0. && d.x > 0.).then_some(value);
            }
        }
        let along = dot(b - a, c - b);
        let span2 = dot(c - b, c - b);
        // The forward, unit-length connector already covers its midpoint.
        // An elongated inset rail keeps the analytic evaluation since the
        // adjacent miter can change the active fragment on that side.
        if half && bc != 0. && ca != 0. && (area < 0. || span2 != 1.) {
            if let Some(byte) = coverage::half(b - a, c - b, bc / area, inside).or_else(|| {
                if inside {
                    None
                } else {
                    coverage::long_half(b - a, c - b, bc / area, inside)
                }
            }) {
                return Some(byte);
            }
        }
        // At half coverage, an axis-aligned or perpendicular connector
        // owns its midpoint. For a sample strictly inside the inner
        // triangle, include the medians, non-obtuse joins and short ramps.
        let shared = bc == 0. && (b.x == c.x || b.y == c.y || along == 0.);
        let interior = inside && bc != 0. && ca != 0. && (bc == ca || along <= 0. || span2 < 1.);
        // If AC is shorter than the rail AB on a reverse sweep, the
        // common diagonal belongs to the lower half of the strip.
        let short_diagonal = half && ca == 0. && area < 0. && dot(c - a, c - a) < dot(b - a, b - a);
        let inclusive = !short_diagonal
            && (a.x == b.x
                || a.y == b.y
                || (bc == 0. && rising(b, c))
                || (ca == 0. && rising(c, a))
                || (half && (shared || interior || span2 > 1. || (area > 0. && span2 == 1.))));
        let alpha = (opaque * 510 + total - u64::from(!inclusive)) / (2 * total);
        Some(alpha as u8)
    });
}

// A clipped miter can make the inset rail cross itself. Collapse the overlap
// to the intersection of its two coverage ramps. The resulting pentagon is
// monotone in the sweep direction, so each new vertex joins the two chains.
fn fold_polygon(dst: &mut Pixmap, poly: [(Point, f32); 5], horizontal: bool) {
    let compare = |i: usize, j: usize| {
        let (a, b) = (poly[i].0, poly[j].0);
        if horizontal {
            a.x.total_cmp(&b.x).then(b.y.total_cmp(&a.y))
        } else {
            a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
        }
    };
    let n = poly.len();
    let mut lo = (0..n).min_by(|&i, &j| compare(i, j)).unwrap_or_default();
    let mut hi = lo;
    for _ in 1..n {
        let (left, right) = ((lo + n - 1) % n, (hi + 1) % n);
        let take_left = compare(left, right).is_lt();
        let next = if take_left { left } else { right };
        if lo != hi {
            let [(a, va), (b, vb), (c, vc)] = [poly[lo], poly[hi], poly[next]];
            raster_triangle(dst, [a, b, c], |area, [ab, bc, ca]| {
                Some(((bc * va + ca * vb + ab * vc) / area).round_ties_even() as u8)
            });
        }
        if take_left {
            lo = left;
        } else {
            hi = right;
        }
    }
}

fn collapse_folds(dst: &mut Pixmap, band: &[Band], horizontal: bool) {
    fn intersect(
        a: Point,
        b: Point,
        c: Point,
        d: Point,
        segment: bool,
    ) -> Option<(Point, f32, f32)> {
        let cross = |u: Point, v: Point| u.x * v.y - u.y * v.x;
        let (u, v) = (b - a, d - c);
        let den = cross(u, v);
        if den == 0. {
            return None;
        }
        let (s, t) = (cross(c - a, v) / den, cross(c - a, u) / den);
        if segment && !(s > 0. && s < 1. && t > 0. && t < 1.) {
            return None;
        }
        Some((a + times(u, s), s, t))
    }

    let n = band.len();
    for i in 0..n {
        // A clipped miter has two outer vertices with one shared inner tip.
        if band[i].inner != band[(i + 1) % n].inner {
            continue;
        }
        for (k, step, sign) in [(i, 1, 1.), (i + 1, n - 1, -1.)] {
            let at = |j| band[(k + j * step) % n];
            let (l, h, a, b) = (at(n - 1).inner, at(1).inner, at(2).inner, at(3).inner);
            let (c, d) = (at(3).outer, at(2).outer);
            if (h.y - a.y) * (at(1).outer.y - d.y) >= 0. {
                continue;
            }
            // Q is the intersection of the inset rails LH and AB. Their
            // outward parallels one physical pixel away meet at R.
            let Some((q, _, _)) = intersect(a, b, l, h, true) else {
                continue;
            };
            let normal = |p: Point| times(unit(Point::from_xy(p.y, -p.x)), sign);
            let (u, v) = (normal(h - l), normal(b - a));
            let Some((r, _, _)) = intersect(l + u, h + u, a + v, b + v, false) else {
                continue;
            };
            let Some((e, s, t)) = intersect(q, snap(r), a, d, true) else {
                continue;
            };
            // Keep the greater interpolated byte at the crossing. Generated
            // intersections reach the rasterizer on its 1/256-pixel grid.
            let cover = (255. * (1. - s.min(t))).floor();
            let sample =
                |p: Point| Point::from_xy((p.x * 256.).round() / 256., (p.y * 256.).round() / 256.);
            let poly = [
                (b, 255.),
                (sample(q), 255.),
                (sample(e), cover),
                (d, 0.),
                (c, 0.),
            ];
            fold_polygon(dst, poly, horizontal);
        }
    }
}

fn fill_shell(
    dst: &mut Pixmap,
    path: &Path,
    matrix: Transform,
    spans: Option<&mut Vec<[u16; 2]>>,
) -> bool {
    let Some(band) = contour(path, matrix).and_then(|pts| border(&pts)) else {
        return false;
    };
    let w = dst.width() as f32;
    if band.iter().any(|b| b.inner.x < 0. || b.inner.x >= w) {
        return false;
    }
    interior(dst, &band, spans);
    let horizontal = path.bounds().width() > path.bounds().height();
    // A folded inner rail at the notch needs monotone strips. Otherwise
    // choose the diagonal in the sweep direction of the longer dimension.
    let folded = band
        .windows(2)
        .any(|v| (v[0].outer.y - v[1].outer.y) * (v[0].inner.y - v[1].inner.y) < 0.);
    for i in 0..band.len() {
        let (mut lo, mut hi) = (band[i], band[(i + 1) % band.len()]);
        let (a, b) = (lo.outer, hi.outer);
        let swap = if folded {
            a.y < b.y || a.y == b.y && a.x < b.x
        } else if horizontal {
            a.x > b.x || a.x == b.x && a.y < b.y
        } else {
            a.y > b.y || a.y == b.y && a.x > b.x
        };
        if swap {
            std::mem::swap(&mut lo, &mut hi);
        }
        triangle(dst, lo.outer, hi.outer, hi.inner, false);
        triangle(dst, hi.inner, lo.inner, lo.outer, true);
    }
    if folded {
        collapse_folds(dst, &band, horizontal);
    }
    true
}

// Only the shell's thin, non-scaling stroke. Pixel coverage falls linearly
// to zero over one physical pixel on either side of the centerline.
struct Rim<'a> {
    dst: &'a mut Pixmap,
    alpha: f32,
}

impl Rim<'_> {
    fn draw(&mut self, path: &Path, matrix: Transform) {
        let map =
            |p: Point| Point::from_xy(matrix.tx + matrix.sx * p.x, matrix.ty + matrix.sy * p.y);
        let mut pen = Point::zero();
        let mut first = pen;
        for segment in path.segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    pen = map(p);
                    first = pen;
                }
                PathSegment::Close => self.line(pen, first),
                PathSegment::LineTo(p) => {
                    let end = map(p);
                    self.line(pen, end);
                    pen = end;
                }
                PathSegment::QuadTo(p, q) => {
                    let end = map(q);
                    self.quad(pen, map(p), end);
                    pen = end;
                }
                PathSegment::CubicTo(p, q, r) => {
                    let end = map(r);
                    self.cubic([pen, map(p), map(q), end], true, true, 0);
                    pen = end;
                }
            }
        }
    }
    fn cubic(&mut self, [a, b, c, d]: [Point; 4], start: bool, end: bool, depth: u8) {
        // Inverse degree elevation gives one possible quadratic control point per tangent.
        let (u, v) = (a + times(b - a, 1.5), d + times(c - d, 1.5));
        if depth >= 8 || dot(u - v, u - v) < 1. {
            let control = match (start, end) {
                (true, false) => u,
                (false, true) => v,
                _ => times(u + v, 0.5),
            };
            self.quad(a, control, d);
            return;
        }
        let mid = |a, b| times(a + b, 0.5);
        let (p, q, r) = (mid(a, b), mid(b, c), mid(c, d));
        let (s, t) = (mid(p, q), mid(q, r));
        let half = mid(s, t);
        self.cubic([a, p, s, half], start, false, depth + 1);
        self.cubic([half, t, r, d], false, end, depth + 1);
    }
    fn line(&mut self, a: Point, b: Point) {
        let d = b - a;
        let len = dot(d, d).sqrt();
        if len <= f32::EPSILON {
            return;
        }
        let dir = times(d, 1. / len);
        self.raster([a, b, b], |p| {
            let x = dot(p - a, dir);
            let y = (p.x - a.x) * dir.y - (p.y - a.y) * dir.x;
            (len.min(1.) * (1. - y.abs()))
                .min(x + 0.5)
                .min(len + 0.5 - x)
        });
    }
    fn quad(&mut self, a: Point, b: Point, c: Point) {
        let ab = b - a;
        let ac = c - a;
        let bc = c - b;
        let det = ab.x * ac.y - ab.y * ac.x;
        if dot(ab, ab) < 0.0625
            || dot(bc, bc) < 0.0625
            || det * det < 0.0625 * dot(ab, ab).max(dot(ac, ac))
        {
            self.line(a, b);
            self.line(b, c);
            return;
        }
        // Stroke the implicit parabola u² = v. Offset the two endpoint
        // tangents by a device pixel, then intersect the outer lines for
        // the tip. Interpolating directly at unsnapped endpoints can shade
        // a shared diagonal twice and miss its immediate neighbor.
        let sign = det.signum();
        let outward = |t: Point| times(Point::from_xy(t.y, -t.x), sign / dot(t, t).sqrt());
        let (n, m) = (outward(ab), outward(bc));
        let lo = dot(n, a + n);
        let hi = dot(m, c + m);
        let inv = 1. / (n.x * m.y - n.y * m.x);
        let tip = Point::from_xy((lo * m.y - hi * n.y) * inv, (n.x * hi - m.x * lo) * inv);
        let vertices = [a + n, a - n, tip, c + m, c - m];
        // Invert the two basis vectors in double precision once. Store
        // the two coordinates on the original floating-point vertices.
        let project = |mid: f64, end: f64| {
            let d = f64::from(ab.x) * f64::from(ac.y) - f64::from(ab.y) * f64::from(ac.x);
            let sx = (mid * f64::from(ac.y) - end * f64::from(ab.y)) / d;
            let sy = (end * f64::from(ab.x) - mid * f64::from(ac.x)) / d;
            let origin = -(sx * f64::from(a.x) + sy * f64::from(a.y)) as f32;
            vertices.map(|p| p.x * sx as f32 + p.y * sy as f32 + origin)
        };
        let along = project(0.5, 1.);
        let height = project(0., 1.);
        let grid = |v: f32| (v * 256.).round_ties_even() / 256.;
        let pixels = vertices.map(|p| Point::from_xy(grid(p.x), grid(p.y)));
        // Triangle tests operate on the 8-bit subpixel grid. Give a shared
        // edge to the top/left primitive and never composite both fragments.
        for [i, j, k] in [[0, 1, 2], [2, 4, 3], [1, 4, 2]] {
            let (l, m, r) = (pixels[i], pixels[j], pixels[k]);
            let cross = |a: Point, b: Point| a.x * b.y - a.y * b.x;
            let area = cross(m - l, r - l);
            if area == 0. {
                continue;
            }
            let inside = |a: Point, b: Point, p: Point| {
                let d = if area > 0. { b - a } else { a - b };
                let value = cross(d, p - a);
                value > 0. || (value == 0. && (d.y < 0. || d.y == 0. && d.x > 0.))
            };
            let gradient = |values: [f32; 5]| {
                let dm = values[j] - values[i];
                let dr = values[k] - values[i];
                Point::from_xy(
                    ((r.y - l.y) * dm - (m.y - l.y) * dr) / area,
                    ((m.x - l.x) * dr - (r.x - l.x) * dm) / area,
                )
            };
            let du = gradient(along);
            let dv = gradient(height);
            self.raster([l, m, r], |p| {
                if !inside(l, m, p) || !inside(m, r, p) || !inside(r, l, p) {
                    return 0.;
                }
                let u = along[i] + dot(p - l, du);
                let v = height[i] + dot(p - l, dv);
                let normal = times(du, 2. * u) - dv;
                1. - (u * u - v).abs() / dot(normal, normal).sqrt()
            });
        }
    }
    fn raster(&mut self, [a, b, c]: [Point; 3], coverage: impl Fn(Point) -> f32) {
        let lo = |a: f32, b: f32, c: f32| (a.min(b).min(c) - 1.).floor() as usize;
        let hi = |a: f32, b: f32, c: f32| (a.max(b).max(c) + 1.).ceil() as usize;
        let (w, h) = (self.dst.width() as usize, self.dst.height() as usize);
        for y in lo(a.y, b.y, c.y)..hi(a.y, b.y, c.y).min(h) {
            for x in lo(a.x, b.x, c.x)..hi(a.x, b.x, c.x).min(w) {
                let value = coverage(Point::from_xy(x as f32 + 0.5, y as f32 + 0.5));
                if value <= 0. || !value.is_finite() {
                    continue;
                }
                let k = (y * w + x) * 4;
                let alpha = u16::from(crate::draw::quantize_channel(f64::from(
                    self.alpha * value.min(1.),
                )));
                for v in &mut self.dst.data_mut()[k..k + 4] {
                    *v = (alpha + (*v as u16 * (255 - alpha) + 127) / 255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{Layout, Motion, Surface};

    #[test]
    fn folded_miter_uses_the_crossing_and_both_sweep_chains() {
        // The inner edge turns back by a quarter pixel and intersects the
        // horizontal rail. Move the intersection past the sample in two steps.
        for (phase, forward, reverse) in [(0., 243, 244), (-0.25, 205, 208)] {
            for mirror in [false, true] {
                let p = |x: f32, y| {
                    let x = x + phase;
                    Point::from_xy(if mirror { 17. - x } else { x }, y)
                };
                let mut band = [
                    Band {
                        inner: p(0., 0.5),
                        outer: p(0., -0.5),
                    },
                    Band {
                        inner: p(9., 0.5),
                        outer: p(13.25, -0.5),
                    },
                    Band {
                        inner: p(9., 0.5),
                        outer: p(13.25, 0.5),
                    },
                    Band {
                        inner: p(8.75, 0.25),
                        outer: p(9.25, 1.25),
                    },
                    Band {
                        inner: p(5.5, 2.75),
                        outer: p(6., 3.25),
                    },
                ];
                if mirror {
                    band.reverse();
                }
                for horizontal in [false, true] {
                    let mut image = Pixmap::new(17, 4).unwrap();
                    collapse_folds(&mut image, &band, horizontal);
                    let expected = if horizontal && !mirror {
                        forward
                    } else {
                        reverse
                    };
                    assert_eq!(image.pixel(8, 0).unwrap().alpha(), expected);
                }
                // A touching edge has no overlap and retains the original fill.
                band[if mirror { 1 } else { 3 }].inner.y = 0.5;
                let mut image = Pixmap::new(17, 4).unwrap();
                collapse_folds(&mut image, &band, true);
                assert!(image.data().iter().all(|&v| v == 0));
            }
        }
    }

    #[test]
    fn axis_aligned_cross_edge_midpoints_round_to_half_alpha() {
        let p = Point::from_xy;
        for (a, b, c, x, y) in [
            (p(2.25, 0.5), p(2., 3.5), p(3., 3.5), 2, 3),
            (p(6.5, 2.25), p(3.5, 2.), p(3.5, 3.), 3, 2),
        ] {
            for inside in [true, false] {
                let mut image = Pixmap::new(8, 8).unwrap();
                triangle(&mut image, a, b, c, inside);
                assert_eq!(image.pixel(x, y).unwrap().alpha(), 128);
            }
        }
    }

    #[test]
    fn minimal_button_matches_the_css_circle_and_clips_partial_layers() {
        let mut dst = Pixmap::new(36, 36).unwrap();
        satellite(&mut dst, 0., 0., 36., 1.);
        // 36 x 36 CSS circle, DPR=1, transparent background, no icon.
        let hash = dst.data().iter().fold(0xcbf29ce484222325u64, |h, &v| {
            (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        });
        assert_eq!(hash, 0x4ab207cc0fa78525);
        for size in [0., 0.8, 5.09375, 31.703125, 36.] {
            for x in [-10., 0.1, 4.9, 64.] {
                satellite(&mut dst, x, -0.7, size, 0.625);
            }
        }
        assert!(dst.pixels().iter().all(|p| p.red() <= p.alpha()));
    }

    #[test]
    fn dark_rim_matches_premultiplied_reference_with_an_open_top() {
        let f = Motion::default().update(Layout::default(), 0.);
        let mut dst = Pixmap::new(768, 90).unwrap();
        let (x, y) = f.origin(768.);
        paint(&mut dst, &f.shape, &f.shape.paths(), x, y, 1., true);
        assert_eq!(dst.pixels()[384].red(), 0);
        let hash = dst.data().iter().fold(0xcbf29ce484222325u64, |h, &v| {
            (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        });
        assert_eq!(hash, 0x324920e4f22ab77d);
    }

    #[test]
    fn idle_rgba_matches_browser_s0_at_reference_scale() {
        let f = Motion::default().update(Layout::default(), 0.);
        let mut dst = Pixmap::new(768, 900).unwrap();
        let (x, y) = f.origin(768.);
        paint(&mut dst, &f.shape, &f.shape.paths(), x, y, 1., false);
        // FNV-1a of the complete decoded S0 reference. See the procedure in
        // evidence/rust-island-20261213/animation/README.md.
        let hash = dst.data().iter().fold(0xcbf29ce484222325u64, |h, &v| {
            (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        });
        assert_eq!(hash, 0xc21d95856d351de0);
    }

    #[test]
    fn transitioning_and_settled_floating_shells_match_reference_bytes() {
        let mut motion = Motion::default();
        motion.update(Layout::default(), 0.);
        let floating = Layout {
            floating: true,
            ..Layout::default()
        };
        let mut image = Pixmap::new(768, 900).unwrap();
        for i in 0..=45 {
            let f = motion.update(floating, f64::from(i) * 16.);
            if i != 6 && i != 45 {
                continue;
            }
            let (x, y) = f.origin(768.);
            image.fill(tiny_skia::Color::TRANSPARENT);
            paint(&mut image, &f.shape, &f.shape.paths(), x, y, 1., false);
            let hash = image.data().iter().fold(0xcbf29ce484222325u64, |h, &v| {
                (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
            });
            // seek/dock 0007-floating and 0046-floating, decoded RGBA.
            assert_eq!(
                hash,
                if i == 6 {
                    0x9e7777ade2149ff5
                } else {
                    0x0a24d827fa328925
                }
            );
        }
    }

    #[test]
    fn split_neck_covers_both_lobes_without_filling_the_waist() {
        let shape = Shape {
            satellite: 0.5,
            neck: true,
            ..Motion::default()
                .update(
                    Layout {
                        surface: Surface::Compact,
                        ..Layout::default()
                    },
                    0.,
                )
                .shape
        };
        let paths = shape.paths();
        let mut dst = Pixmap::new(320, 40).unwrap();
        bridge(
            &mut dst,
            paths.neck.as_ref().unwrap(),
            Transform::identity(),
        );
        let sample = |x, y| dst.pixel(x, y).unwrap().alpha();
        assert_eq!(sample(270, 4), 0);
        assert_eq!(sample(270, 9), 255);
        let (left, diameter) = shape.satellite_geometry();
        let end = (left + diameter * 0.5) as u32;
        assert!(sample(255, 4) > 0 && sample(end - 1, 4) > 0);
    }

    #[test]
    fn moving_ears_keep_a_connected_black_center_at_fractional_dpi() {
        let mut m = Motion::default();
        m.update(Layout::default(), 0.);
        let floating = Layout {
            floating: true,
            ..Layout::default()
        };
        m.update(floating, 0.);
        let mut dst = Pixmap::new(400, 110).unwrap();
        for i in 1..60 {
            let f = m.update(floating, f64::from(i) * 16.);
            let (x, y) = f.origin(320.);
            dst.fill(tiny_skia::Color::TRANSPARENT);
            paint(&mut dst, &f.shape, &f.shape.paths(), x, y, 1.25, false);
            let mid = ((y + f.shape.height / 2.) * 1.25).floor() as usize;
            let row = &dst.pixels()[mid * 400..(mid + 1) * 400];
            assert!(row[130..270].iter().all(|p| p.alpha() == 255));
            assert_eq!(row[100].alpha(), 0);
            assert_eq!(row[300].alpha(), 0);
        }
    }

    #[test]
    fn narrow_canvas_clips_the_body_for_both_docks_and_fractional_scale() {
        for width in [1, 3, 13, 65, 97, 124, 144] {
            for dpi in [0.5, 1., 1.25, 2., 2.25] {
                let canvas_width = f64::from(width) / dpi;
                for floating in [true, false] {
                    let layout = Layout {
                        floating,
                        available: canvas_width,
                        canvas_width,
                        ..Layout::default()
                    };
                    let f = Motion::default().update(layout, 0.);
                    let (x, y) = f.origin(canvas_width);
                    let mut dst = Pixmap::new(width, 96).unwrap();
                    paint(&mut dst, &f.shape, &f.shape.paths(), x, y, dpi, true);
                    assert!(dst.pixels().iter().all(|p| p.red() <= p.alpha()
                        && p.green() <= p.alpha()
                        && p.blue() <= p.alpha()));
                    let center =
                        ((f.shape.top + 16.) * dpi) as usize * width as usize + width as usize / 2;
                    assert_eq!(dst.pixels()[center].alpha(), 255);
                }
            }
        }
    }

    #[test]
    fn first_expand_frame_snaps_svg_origin_but_not_the_input_or_drag() {
        let mut m = Motion::default();
        m.update(Layout::default(), 0.);
        let rich = Layout {
            surface: Surface::Rich,
            ..Default::default()
        };
        m.update(rich, 0.);
        let f = m.update(rich, 16.);
        let (x, y) = f.origin(768.);
        assert_eq!(x, 318.5625);
        let matrix = viewport(&f.shape, x, y, 1.);
        assert!((matrix.tx - 319.).abs() < 0.01);
        let shape = Shape {
            shift: 0.375,
            ..f.shape
        };
        let moved = viewport(&shape, x + shape.shift, y, 1.);
        assert_eq!(moved.tx - matrix.tx, 0.375);
        assert_eq!(moved.sx, moved.sy);
    }

    #[test]
    fn resting_shell_does_not_expand_into_the_input_fringe() {
        let f = Motion::default().update(Layout::default(), 0.);
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let (x, y) = f.origin(768.);
            let mut dst = Pixmap::new((768. * scale) as u32, 80).unwrap();
            paint(&mut dst, &f.shape, &f.shape.paths(), x, y, scale, false);
            let row = (12. * scale) as usize * dst.width() as usize;
            let left = x * scale;
            assert_eq!(dst.pixels()[row + left.ceil() as usize].alpha(), 255);
            assert_eq!(dst.pixels()[row + left.floor() as usize - 1].alpha(), 0);
        }
    }
}
