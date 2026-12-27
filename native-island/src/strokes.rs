//! Device-space coverage for SVG round strokes, including the two independent
//! circles of a progress indicator. No raster assets or icon-specific masks.
//! Geometry references: Skia's Ganesh GrOvalOpFactory and AAHairLinePathRenderer
//! for analytic primitives, SkAnalyticEdge for curved scan conversion.
use tiny_skia::{
    Color, LineCap, LineJoin, Mask, Path, PathBuilder, PathSegment, Pixmap, Point, Stroke,
    Transform,
};
mod arc_length;
mod curves;
mod integrate;
use curves::{flatten, quadratic, quant, Segment};

pub fn closed_ring(radius: f32, ratio: f64) -> bool {
    arc_length::sweep(radius, ratio) == std::f32::consts::TAU
}

pub struct Brush<'a> {
    dst: &'a mut Pixmap,
    mask: Option<&'a Mask>,
    matrix: Transform,
    origin: Point,
    isolated: bool,
    ink: [u8; 4],
}

#[derive(Clone, Copy)]
enum Blend {
    Continuous,
    Unorm8,
}

fn mul(p: Point, k: f32) -> Point {
    Point::from_xy(p.x * k, p.y * k)
}
fn dot(a: Point, b: Point) -> f32 {
    a.x * b.x + a.y * b.y
}
fn cross(a: Point, b: Point) -> f32 {
    a.x * b.y - a.y * b.x
}
fn snap(p: Point) -> Point {
    Point::from_xy(
        (p.x * 256.).round_ties_even() / 256.,
        (p.y * 256.).round_ties_even() / 256.,
    )
}

impl<'a> Brush<'a> {
    pub fn new(
        dst: &'a mut Pixmap,
        mask: Option<&'a Mask>,
        matrix: Transform,
        color: Color,
        device_origin: (i32, i32),
    ) -> Self {
        let c = color.to_color_u8();
        Self {
            dst,
            mask,
            matrix,
            origin: Point::from_xy(device_origin.0 as f32, device_origin.1 as f32),
            isolated: false,
            ink: [c.red(), c.green(), c.blue(), c.alpha()],
        }
    }

    pub fn isolated(mut self, isolated: bool) -> Self {
        self.isolated = isolated;
        self
    }

    fn blend(&mut self, x: usize, y: usize, coverage: f32, mode: Blend) {
        if coverage <= 0. {
            return;
        }
        let index = y * self.dst.width() as usize + x;
        let mask = self.mask.map_or(1., |m| m.data()[index] as f32 / 255.);
        let [r, g, b, a] = self.ink;
        let alpha = mask * coverage.min(1.) * (a as f32 / 255.);
        // For hairlines the GPU quantizes both the source alpha and the
        // premultiplied color independently before source-over blending.
        let source = |v: f32| match mode {
            Blend::Continuous => v,
            Blend::Unorm8 => v.round_ties_even(),
        };
        let keep = match mode {
            Blend::Continuous => 1. - alpha,
            Blend::Unorm8 => 1. - source(alpha * 255.) / 255.,
        };
        for (dst, src) in self.dst.data_mut()[index * 4..][..4]
            .iter_mut()
            .zip([r, g, b, 255])
        {
            *dst = (*dst as f32 * keep + source(src as f32 * alpha)).round() as u8;
        }
    }

    fn raster(&mut self, min: Point, max: Point, mode: Blend, coverage: impl Fn(Point) -> f32) {
        let (w, h) = (self.dst.width() as usize, self.dst.height() as usize);
        for y in min.y.floor() as usize..h.min(max.y.ceil() as usize) {
            for x in min.x.floor() as usize..w.min(max.x.ceil() as usize) {
                self.blend(
                    x,
                    y,
                    coverage(Point::from_xy(x as f32 + 0.5, y as f32 + 0.5)),
                    mode,
                );
            }
        }
    }

    // Use top/left inclusion so a shared diagonal is never blended twice.
    fn triangle(
        &mut self,
        [x, y, z]: [Point; 3],
        mode: Blend,
        coverage: impl Fn(f32, f32, f32) -> f32,
    ) {
        let area = cross(y - x, z - x);
        if area == 0. {
            return;
        }
        let min = Point::from_xy(x.x.min(y.x).min(z.x), x.y.min(y.y).min(z.y));
        let max = Point::from_xy(x.x.max(y.x).max(z.x), x.y.max(y.y).max(z.y));
        self.raster(min, max, mode, |p| {
            let inside = |a: Point, b: Point| {
                let (a, b) = if area < 0. { (b, a) } else { (a, b) };
                let s = cross(b - a, p - a);
                s > 0. || (s == 0. && (b.y < a.y || b.y == a.y && b.x > a.x))
            };
            if !inside(x, y) || !inside(y, z) || !inside(z, x) {
                return 0.;
            }
            coverage(
                cross(z - y, p - y) / area,
                cross(x - z, p - z) / area,
                cross(y - x, p - x) / area,
            )
        });
    }

    fn segment(&mut self, a: Point, b: Point, width: f32) {
        // Traverse the strip from the upper endpoint in either path direction.
        let (a, b) = if width <= 1. && a.y > b.y {
            (b, a)
        } else {
            (a, b)
        };
        let delta = b - a;
        let length = dot(delta, delta).sqrt();
        if length <= f32::EPSILON {
            return;
        }
        let u = mul(delta, 1. / length);
        if width <= 1. {
            // The f32 outset and 1/256-pixel snap happen on the device,
            // even when the target pixmap is a tightly cropped layer.
            let (a, b) = (a + self.origin, b + self.origin);
            let m = mul(u, 0.5);
            let n = Point::from_xy(u.y, -u.x);
            let (lo, hi) = if length < 1. {
                (b - m, a + m)
            } else {
                (a + m, b - m)
            };
            let alpha = (width * 255.).round() / 255. * length.min(1.);
            let pts =
                [lo, hi, a - m + n, b + m + n, a - m - n, b + m - n].map(|p| snap(p) - self.origin);
            // Both strips share vertex 0 as the diagonal origin. Swapping
            // a diagonal changes interpolation after vertex snapping.
            for [i, j, k] in [
                [0, 1, 3],
                [0, 3, 2],
                [0, 4, 5],
                [0, 5, 1],
                [0, 2, 4],
                [1, 5, 3],
            ] {
                self.triangle([pts[i], pts[j], pts[k]], Blend::Unorm8, |p, q, r| {
                    let weight = |index| if index < 2 { alpha } else { 0. };
                    p * weight(i) + q * weight(j) + r * weight(k)
                });
            }
            return;
        }
        let pad = 0.5 + width * 0.5;
        let min = Point::from_xy(a.x.min(b.x) - pad, a.y.min(b.y) - pad);
        let max = Point::from_xy(a.x.max(b.x) + pad, a.y.max(b.y) + pad);
        self.raster(min, max, Blend::Continuous, |p| {
            let x = dot(p - a, u);
            let y = cross(u, p - a);
            let dx = x - x.clamp(0., length);
            pad - (dx * dx + y * y).sqrt()
        });
    }

    // The circle uses an octagonal triangle strip. The rasterizer snaps the
    // screen vertices to 8-bit subpixels, but interpolates the original vectors.
    fn circle(&mut self, center: Point, r: f32, width: f32) {
        let outer = r + 0.5 * width + 0.5;
        // In the offscreen pass a subpixel inner edge still attenuates
        // a tiny stroke at the center. Its tessellation radius cannot be
        // negative, but its antialias ramp can extend past the center.
        let ramp = r - 0.5 * width - 0.5;
        let inner = ramp.max(0.);
        let stroked = inner > 0. || (self.isolated && ramp > -0.5);
        let k = std::f32::consts::SQRT_2 - 1.;
        let vertices = [
            (-k, -1.),
            (k, -1.),
            (1., -k),
            (1., k),
            (k, 1.),
            (-k, 1.),
            (-1., k),
            (-1., -k),
        ];
        let radial = |i: usize, r: f32| {
            let (x, y) = vertices[i % 8];
            Point::from_xy(x * r, y * r)
        };
        let inset = |i| {
            let u = radial(i, 1.);
            // Ganesh's inner octagon is inset slightly more than cos(pi/8).
            let map = |x: f32| {
                x.signum()
                    * inner
                    * if x.abs() == 1. {
                        0.9235795
                    } else {
                        std::f32::consts::FRAC_PI_8.sin()
                    }
            };
            Point::from_xy(map(u.x), map(u.y))
        };
        let point = |v: Point| snap(center + v);
        for i in 0..8 {
            let a = radial(i, outer);
            let b = radial(i + 1, outer);
            let c = inset(i + 1);
            let d = inset(i);
            for [u, v, w] in [[a, b, c], [a, c, d]] {
                self.triangle(
                    [point(u), point(v), point(w)],
                    Blend::Continuous,
                    |_, q, r| {
                        let vector = u + mul(v - u, q) + mul(w - u, r);
                        let d = dot(vector, vector).sqrt();
                        if stroked {
                            (outer - d).min(1.) * (d - ramp).clamp(0., 1.)
                        } else {
                            outer - d
                        }
                    },
                );
            }
        }
    }

    /// The check's dash advances along two diagonal segments. Clip its
    /// centerline first so an incomplete stroke has just one pair of caps.
    pub fn check(&mut self, distance: f64) {
        let d = (distance as f32).clamp(0., 16.);
        let mut a = Point::from_xy(20., 6.);
        let mut b = a + Point::from_xy(-d.min(11.), d.min(11.));
        let cut = (d - 11.).max(0.);
        let mut end = b - Point::from_xy(cut, cut);
        for p in [&mut a, &mut b, &mut end] {
            self.matrix.map_point(p);
        }
        self.round_polyline(a, b, end, 2. * self.matrix.sx);
    }

    /// Trace an open stroke in device space. Sweep the outer join once,
    /// passing through the pivot on the concave side. The inner edges may
    /// cross for a short second segment. The winding mask handles that
    /// crossing before the color is composited.
    fn round_polyline(&mut self, mut a: Point, b: Point, mut end: Point, width: f32) -> bool {
        use std::f32::consts::PI;
        if cross(b - a, end - b) < 0. {
            std::mem::swap(&mut a, &mut end);
        }
        let (u, v) = (b - a, end - b);
        if dot(u, u) < 1e-8 {
            return false;
        }
        let joined = dot(v, v) > 1e-8;
        let start = u.y.atan2(u.x);
        let turn = cross(u, v).atan2(dot(u, v));
        if joined && !(0.001..=PI - 0.001).contains(&turn) {
            return false;
        }
        let radius = width * 0.5;
        let n = polar(Point::zero(), radius, start);
        let cap = if joined { v.y.atan2(v.x) } else { start };
        let next = polar(Point::zero(), radius, cap);
        let mut path = PathBuilder::new();
        path.move_to(a.x + n.x, a.y + n.y);
        path.line_to(b.x + n.x, b.y + n.y);
        if joined {
            arc(&mut path, b, radius, start, turn);
            path.line_to(end.x + next.x, end.y + next.y);
        }
        arc(&mut path, end, radius, cap, PI);
        if joined {
            path.line_to(b.x - next.x, b.y - next.y);
            path.line_to(b.x, b.y);
            path.line_to(b.x - n.x, b.y - n.y);
        }
        path.line_to(a.x - n.x, a.y - n.y);
        arc(&mut path, a, radius, start + PI, PI);
        path.close();
        if let Some(outline) = path.finish() {
            self.area(&outline);
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub fn line(&mut self, x: f64, y: f64, x2: f64, y2: f64, width: f64) {
        let mut a = Point::from_xy(x as f32, y as f32);
        let mut b = Point::from_xy(x2 as f32, y2 as f32);
        self.matrix.map_point(&mut a);
        self.matrix.map_point(&mut b);
        self.segment(a, b, width as f32 * self.matrix.sx);
    }

    pub fn ring(&mut self, x: f64, y: f64, r: f64, width: f64, ratio: f64, dashed: bool) {
        if ratio <= 0. || width <= 0. || r <= 0. {
            return;
        }
        let mut center = Point::from_xy(x as f32, y as f32);
        self.matrix.map_point(&mut center);
        let r = r as f32 * self.matrix.sx;
        let width = width as f32 * self.matrix.sx;
        if !dashed {
            self.circle(center, r, width);
            return;
        }
        let mut path = PathBuilder::new();
        use std::f32::consts::{PI, TAU};
        let end = arc_length::sweep(r, ratio);
        let shift = Point::from_xy(
            (center.x - r - width).floor(),
            (center.y - r - width).floor(),
        );
        let center = center - shift;
        let half = width * 0.5;
        path.move_to(center.x, center.y - r - half);
        arc_length::append(&mut path, center, r + half, end, false);
        if end < TAU {
            arc(&mut path, polar(center, r, end), half, end, PI);
        } else {
            path.close();
            path.move_to(center.x, center.y - r + half);
        }
        arc_length::append(&mut path, center, r - half, end, true);
        if end < TAU {
            arc(&mut path, polar(center, r, 0.), half, PI, PI);
        }
        path.close();
        if let Some(path) = path.finish() {
            self.area_offset(&path, shift);
        }
    }

    pub fn icon(&mut self, path: &Path, width: f64, svg_lines: bool) {
        let Some(path) = path.clone().transform(self.matrix) else {
            return;
        };
        let width = width as f32 * self.matrix.sx;
        let mut part = PathBuilder::new();
        let mut commands = 0;
        let mut curves = 0;
        // Each Lucide element is painted independently. Their crossings are
        // composited in SVG order instead of becoming one opaque union.
        for segment in path.segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    if let Some(previous) = part.finish() {
                        self.part(&previous, width, commands, curves, svg_lines);
                    }
                    part = PathBuilder::new();
                    commands = 0;
                    curves = 0;
                    part.move_to(p.x, p.y);
                }
                PathSegment::LineTo(p) => {
                    part.line_to(p.x, p.y);
                    commands += 1;
                }
                PathSegment::CubicTo(a, b, c) => {
                    part.cubic_to(a.x, a.y, b.x, b.y, c.x, c.y);
                    commands += 1;
                    curves += 1;
                }
                PathSegment::QuadTo(a, b) => {
                    part.quad_to(a.x, a.y, b.x, b.y);
                    commands += 1;
                    curves += 1;
                }
                PathSegment::Close => part.close(),
            }
        }
        if let Some(previous) = part.finish() {
            self.part(&previous, width, commands, curves, svg_lines);
        }
    }

    /// Preserve complete quarter turns at each rounded polygon vertex.
    /// Walk the inset contour in the reverse direction to leave a hole.
    fn triangle_stroke(&mut self, vertices: &[Point], width: f32) -> bool {
        use std::f32::consts::FRAC_PI_2;
        let mut p = [vertices[0], vertices[1], vertices[2]];
        let area = cross(p[1] - p[0], p[2] - p[0]);
        if area.abs() < 1e-5 {
            return false;
        }
        if area < 0. {
            p.swap(1, 2);
        }
        let edges = [p[1] - p[0], p[2] - p[1], p[0] - p[2]];
        if edges.iter().any(|e| dot(*e, *e) < 1e-5) {
            return false;
        }
        let normals = edges.map(|e| mul(Point::from_xy(e.y, -e.x), width * 0.5 / dot(e, e).sqrt()));
        let mut path = PathBuilder::new();
        let first = p[0] + normals[0];
        path.move_to(first.x, first.y);
        for i in 0..3 {
            let j = (i + 1) % 3;
            let pt = p[j] + normals[i];
            path.line_to(pt.x, pt.y);
            let t = edges[i].y.atan2(edges[i].x);
            let delta = cross(edges[i], edges[j]).atan2(dot(edges[i], edges[j]));
            if delta > FRAC_PI_2 {
                arc(&mut path, p[j], width * 0.5, t, FRAC_PI_2);
                arc(
                    &mut path,
                    p[j],
                    width * 0.5,
                    t + FRAC_PI_2,
                    delta - FRAC_PI_2,
                );
            } else {
                arc(&mut path, p[j], width * 0.5, t, delta);
            }
        }
        path.close();
        let start = p[0] - normals[2];
        path.move_to(start.x, start.y);
        for j in [2, 1, 0] {
            let a = p[j] - normals[j];
            let b = p[j] - normals[(j + 2) % 3];
            path.line_to(a.x, a.y);
            path.line_to(p[j].x, p[j].y);
            path.line_to(b.x, b.y);
        }
        path.close();
        if let Some(outline) = path.finish() {
            self.area(&outline);
            true
        } else {
            false
        }
    }

    fn part(&mut self, path: &Path, width: f32, commands: usize, curves: usize, svg_lines: bool) {
        if curves == 0
            && matches!(path.segments().last(), Some(PathSegment::Close))
            && (commands == 2 || commands == 3 && path.points().first() == path.points().last())
            && self.triangle_stroke(path.points(), width)
        {
            return;
        }
        if commands - curves == 4
            && curves == 4
            && matches!(path.segments().last(), Some(PathSegment::Close))
        {
            let b = path.bounds();
            let r = path.points()[0].x - b.left();
            let (x0, x1) = (b.left() + r, b.right() - r);
            let (y0, y1) = (b.top() + r, b.bottom() - r);
            let on_edges = |p: Point| {
                let horizontal = p.y == b.top() || p.y == b.bottom();
                let vertical = p.x == b.left() || p.x == b.right();
                horizontal && ((p.x - x0).abs() < 0.001 || (p.x - x1).abs() < 0.001)
                    || vertical && ((p.y - y0).abs() < 0.001 || (p.y - y1).abs() < 0.001)
            };
            if x0 <= x1
                && y0 <= y1
                && r > 0.
                && path.segments().all(|op| match op {
                    PathSegment::MoveTo(p)
                    | PathSegment::LineTo(p)
                    | PathSegment::CubicTo(_, _, p)
                    | PathSegment::QuadTo(_, p) => on_edges(p),
                    _ => true,
                })
            {
                let min = Point::from_xy(b.left() - width, b.top() - width);
                let max = Point::from_xy(b.right() + width, b.bottom() + width);
                self.raster(min, max, Blend::Continuous, |p| {
                    let (dx, dy) = (p.x - p.x.clamp(x0, x1), p.y - p.y.clamp(y0, y1));
                    let d = (dx * dx + dy * dy).sqrt();
                    if r >= width * 0.5 && x0 <= p.x && p.x < x1 && y0 <= p.y && p.y < y1 {
                        return 0.;
                    }
                    let d = if r < width * 0.5 && d == 0. {
                        (x0 - p.x).max(p.x - x1).max(y0 - p.y).max(p.y - y1)
                    } else {
                        d
                    };
                    0.5 + width * 0.5 - (r - d).abs()
                });
                return;
            }
        }
        if curves == 0 && width > 1. && !matches!(path.segments().last(), Some(PathSegment::Close))
        {
            let v = path.points();
            if commands == 2 && self.round_polyline(v[0], v[1], v[2], width) {
                return;
            }
            // A diagonal SVG path gets round contour caps. A native line
            // primitive and axis-aligned segments use distance coverage.
            if commands == 1
                && !svg_lines
                && v[0].x != v[1].x
                && v[0].y != v[1].y
                && self.round_polyline(v[0], v[1], v[1], width)
            {
                return;
            }
        }
        if curves == 0 && (commands == 1 || width <= 1.) {
            for pair in path.points().windows(2) {
                self.segment(pair[0], pair[1], width);
            }
            if matches!(path.segments().last(), Some(PathSegment::Close)) {
                let points = path.points();
                self.segment(points[points.len() - 1], points[0], width);
            }
            return;
        }
        if commands == curves && curves >= 4 && path.points().first() == path.points().last() {
            let b = path.bounds();
            let c = Point::from_xy(b.left() + b.width() * 0.5, b.top() + b.height() * 0.5);
            let r = b.width() * 0.5;
            if (b.width() - b.height()).abs() < 0.001
                && path.segments().all(|op| match op {
                    PathSegment::CubicTo(_, _, p)
                    | PathSegment::QuadTo(_, p)
                    | PathSegment::MoveTo(p) => (dot(p - c, p - c).sqrt() - r).abs() < 0.001,
                    _ => true,
                })
            {
                self.circle(c, r, width);
                return;
            }
        }
        self.stroke(path, width);
    }

    pub fn miter(&mut self, path: &Path, width: f32) {
        let style = Stroke {
            width: width * self.matrix.sx,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            ..Default::default()
        };
        if let Some(outline) = path
            .clone()
            .transform(self.matrix)
            .and_then(|p| p.stroke(&style, 1.))
        {
            self.area(&outline);
        }
    }

    /// The source plate uses CSS corner-shape: squircle and a radius of
    /// 22.37%. The SVG island and its input outline keep their own authored
    /// cubics. Here the two handles are the curvature-4 values of Blink's
    /// superellipse approximation (platform/geometry/path_builder.cc).
    pub fn squircle(&mut self, side: f32) {
        const HANDLE: f32 = 0.44005276;
        const TANGENT: f32 = 0.16052364;
        const MID: f32 = 0.8408964; // 2^(-1/4)
        let radius = side * 0.2237;
        let mut path = PathBuilder::new();
        path.move_to(radius, 0.);
        for corner in 0..4 {
            let rotate = |u: f32, v: f32| {
                let (x, y) = (side - radius + u * radius, radius - v * radius);
                match corner {
                    0 => (x, y),
                    1 => (side - y, x),
                    2 => (side - x, side - y),
                    _ => (y, side - x),
                }
            };
            let (x, y) = rotate(0., 1.);
            path.line_to(x, y);
            let (a, b) = rotate(HANDLE, 1.);
            let (c, d) = rotate(MID - TANGENT, MID + TANGENT);
            let (x, y) = rotate(MID, MID);
            path.cubic_to(a, b, c, d, x, y);
            let (a, b) = rotate(MID + TANGENT, MID - TANGENT);
            let (c, d) = rotate(1., HANDLE);
            let (x, y) = rotate(1., 0.);
            path.cubic_to(a, b, c, d, x, y);
        }
        path.close();
        if let Some(outline) = path.finish().and_then(|p| p.transform(self.matrix)) {
            self.area(&outline);
        }
    }

    pub fn outline(&mut self, path: &Path, width: f64) {
        if let Some(path) = path.clone().transform(self.matrix) {
            self.stroke(&path, width as f32 * self.matrix.sx);
        }
    }

    fn stroke(&mut self, path: &Path, width: f32) {
        let style = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        if let Some(outline) = path.stroke(&style, 1.) {
            self.area(&outline);
        }
    }

    // Keep vector geometry local to the symbol when possible. Large
    // translations can otherwise move a cap or join by one subpixel.
    fn area(&mut self, path: &Path) {
        self.area_offset(path, Point::zero());
    }
    fn area_offset(&mut self, path: &Path, offset: Point) {
        let mut edges = Vec::new();
        let (mut a, mut start) = (Point::zero(), Point::zero());
        for segment in path.segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    a = p;
                    start = p;
                }
                PathSegment::LineTo(p) => {
                    edges.push((quant(a), quant(p), None));
                    a = p;
                }
                PathSegment::Close => {
                    edges.push((quant(a), quant(start), None));
                    a = start;
                }
                PathSegment::CubicTo(p, q, b) => {
                    flatten(&mut edges, a, p, q, b, 0);
                    a = b;
                }
                PathSegment::QuadTo(p, b) => {
                    quadratic(&mut edges, a, p, b);
                    a = b;
                }
            }
        }
        // Dense curves already advance at the finest scan resolution.
        // Bound the extra intersection work to sparse outlines.
        let bounds = path.bounds();
        let height = (bounds.bottom().ceil() - bounds.top().floor()) as usize;
        integrate::paint(self, &edges, offset, path.points().len() <= 2 * height);
    }
}

fn polar(c: Point, r: f32, theta: f32) -> Point {
    // Quarter turns and their diagonal midpoints must land on the
    // same vertex from either direction of travel.
    let phase = theta / std::f32::consts::FRAC_PI_4;
    if (phase - phase.round()).abs() < 1e-5 {
        let q = std::f32::consts::FRAC_1_SQRT_2;
        let (x, y) = [
            (0., -1.),
            (q, -q),
            (1., 0.),
            (q, q),
            (0., 1.),
            (-q, q),
            (-1., 0.),
            (-q, -q),
        ][(phase.round() as i32).rem_euclid(8) as usize];
        return c + Point::from_xy(r * x, r * y);
    }
    let (sin, cos) = theta.sin_cos();
    c + Point::from_xy(sin * r, -cos * r)
}

fn arc(path: &mut PathBuilder, c: Point, r: f32, start: f32, sweep: f32) {
    // Bisect until the tangent quadratic differs from the circular
    // midpoint by at most a quarter of a physical pixel. Round caps
    // are described by two quarter circles, also at very small scales.
    let mut count = 1_f32;
    while count < 32. {
        let d = (sweep.abs() / (count * 2.)).cos();
        if d > 0. && (1. - d) * (1. - d) * r < 0.5 * d {
            break;
        }
        count *= 2.;
    }
    let theta = sweep / count;
    for i in 0..count as i32 {
        let a = start + i as f32 * theta;
        // Intersection of the two endpoint tangents.
        let u = polar(Point::zero(), 1., a);
        let v = polar(Point::zero(), 1., a + theta);
        let k = c + mul(u + v, r / (1. + dot(u, v)));
        let p = polar(c, r, a + theta);
        path.quad_to(k.x, k.y, p.x, p.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_uses_a_single_round_join_and_preserves_the_first_cap() {
        let mask = |diagonal: f64| {
            let mut p = Pixmap::new(24, 24).unwrap();
            Brush::new(&mut p, None, Transform::identity(), Color::WHITE, (0, 0)).check(diagonal);
            p
        };
        assert!(mask(0.).data().iter().all(|n| *n == 0));
        let first = mask(8.);
        let joined = mask(14.);
        assert_eq!(first.pixel(19, 6), joined.pixel(19, 6));
        assert_eq!(first.pixel(9, 16).unwrap().alpha(), 0);
        assert!(joined.pixel(9, 16).unwrap().alpha() > 180);
        assert!(joined.pixel(6, 14).unwrap().alpha() > 0);
        assert_eq!(mask(16.).data(), mask(30.).data());
    }
    #[test]
    fn moving_partial_rings_keep_local_coverage_at_large_offsets() {
        let render = |x: f64, y: f64, fraction: f64| {
            let mut image = Pixmap::new((x as u32) + 64, (y as u32) + 64).unwrap();
            Brush::new(
                &mut image,
                None,
                Transform::identity(),
                Color::WHITE,
                (0, 0),
            )
            .ring(x + 30.375, y + 27.25, 15., 3., fraction, true);
            image
                .clone_rect(tiny_skia::IntRect::from_xywh(x as i32, y as i32, 64, 64).unwrap())
                .unwrap()
        };
        for amount in [0.003, 0.075, 0.15, 0.25, 0.61, 0.905, 1.] {
            let reference = render(0., 0., amount);
            let translated = render(544., 113., amount);
            assert!(reference.pixels().iter().any(|p| p.alpha() > 0));
            assert_eq!(reference.data(), translated.data());
            assert_eq!(reference.pixel(30, 27).unwrap().alpha(), 0);
        }
    }

    #[test]
    fn quarter_turns_return_to_the_same_tangent_even_in_reverse() {
        let center = Point::from_xy(32., 32.);
        for r in [1.5, 12., 24., 96.] {
            assert_eq!(
                polar(center, r, 0.),
                polar(center, r, std::f32::consts::TAU)
            );
            assert_eq!(
                polar(center, r, -std::f32::consts::FRAC_PI_2),
                Point::from_xy(32. - r, 32.)
            );
        }
    }

    #[test]
    fn diagonal_coverage_survives_layer_cropping_and_reversed_endpoints() {
        let mut full = Pixmap::new(576, 32).unwrap();
        let mut tile = Pixmap::new(12, 12).unwrap();
        Brush::new(&mut full, None, Transform::identity(), Color::WHITE, (0, 0))
            .line(535., 19., 541., 25., 0.875);
        Brush::new(
            &mut tile,
            None,
            Transform::identity(),
            Color::WHITE,
            (532, 16),
        )
        .line(9., 9., 3., 3., 0.875);
        for y in 0..12 {
            for x in 0..12 {
                assert_eq!(tile.pixel(x, y), full.pixel(x + 532, y + 16));
            }
        }
        // The two sides of the diagonal straddle a UNORM8 rounding boundary.
        assert_eq!(tile.pixel(5, 6).unwrap().alpha(), 65);
        assert_eq!(tile.pixel(6, 5).unwrap().alpha(), 66);
    }

    #[test]
    fn hairline_rounds_premultiplied_channels_before_source_over() {
        let mut pixmap = Pixmap::new(12, 12).unwrap();
        pixmap.fill(Color::from_rgba8(36, 36, 36, 255));
        Brush::new(
            &mut pixmap,
            None,
            Transform::identity(),
            Color::from_rgba8(255, 128, 0, 255),
            (0, 0),
        )
        .line(3., 3., 9., 9., 0.875);
        let edge = pixmap.pixel(4, 3).unwrap();
        assert_eq!([edge.red(), edge.green(), edge.blue()], [93, 60, 27]);
        assert_eq!(edge.alpha(), 255);
    }

    #[test]
    fn progress_is_clockwise_and_has_round_caps() {
        let mut pixmap = Pixmap::new(36, 36).unwrap();
        Brush::new(
            &mut pixmap,
            None,
            Transform::identity(),
            Color::WHITE,
            (0, 0),
        )
        .ring(18., 18., 15., 3., 0.25, true);
        for (x, y) in [(18, 3), (17, 3), (33, 17), (33, 18)] {
            assert!(pixmap.pixel(x, y).unwrap().alpha() > 160);
        }
        for (x, y) in [(3, 18), (18, 33), (18, 18)] {
            assert_eq!(pixmap.pixel(x, y).unwrap().alpha(), 0);
        }
    }

    #[test]
    fn closed_track_keeps_the_hole_and_has_no_seam() {
        let mut pixmap = Pixmap::new(48, 48).unwrap();
        Brush::new(
            &mut pixmap,
            None,
            Transform::from_scale(2., 2.),
            Color::WHITE,
            (0, 0),
        )
        .ring(12., 12., 9., 1.5, 1., false);
        for (x, y) in [(24, 6), (24, 42), (6, 24), (42, 24)] {
            assert_eq!(pixmap.pixel(x, y).unwrap().alpha(), 255);
        }
        assert_eq!(pixmap.pixel(24, 24).unwrap().alpha(), 0);
    }

    #[test]
    fn line_obeys_the_native_layer_mask() {
        let mut pixmap = Pixmap::new(16, 4).unwrap();
        let mut mask = Mask::new(16, 4).unwrap();
        mask.data_mut()[16..24].fill(255);
        Brush::new(
            &mut pixmap,
            Some(&mask),
            Transform::identity(),
            Color::WHITE,
            (0, 0),
        )
        .line(1., 1.5, 15., 1.5, 1.);
        assert_eq!(pixmap.pixel(2, 1).unwrap().alpha(), 255);
        assert_eq!(pixmap.pixel(12, 1).unwrap().alpha(), 0);
    }
}
