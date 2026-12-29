//! Single vector owner for both the composited island and its input region.
use super::{Layout, Surface};
use std::f64::consts::{PI, TAU};
use tiny_skia::{Path, PathBuilder};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Shape {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub ear: f64,
    pub top: f64,
    pub satellite: f64,
    pub shift: f64,
    pub neck: bool,
}

pub struct Paths {
    /// All paths are local to the upper-left of the body (ears excluded).
    pub body: Path,
    pub rim: Path,
    pub satellite: Option<Path>,
    pub neck: Option<Path>,
    /// Native coordinates include the vertical offset but not horizontal shift.
    pub polygons: Vec<Vec<[f64; 2]>>,
}

pub(super) fn radius_at(h: f64) -> f64 {
    if h <= 32. {
        return (h * 0.5).max(0.);
    }
    let (mut height, mut radius) = (32., 16.);
    for (next, r) in [(36., 18.), (88., 36.), (168., 40.), (280., 44.)] {
        if h <= next {
            return radius + (r - radius) * (h - height) / (next - height);
        }
        (height, radius) = (next, r);
    }
    44.
}

fn floor_grid(v: f64) -> f64 {
    (v / 4.).floor() * 4.
}

impl Layout {
    fn lab_size(self) -> (f64, f64, f64) {
        let (scale, w) = (self.text_scale, self.available);
        let max_height = (self.height - 16.).max(120.);
        let (base, normal, accessible, radius) = match self.surface {
            Surface::LabAlert => (372_f64.min(w - 24.), 88., 32. + 56. * scale, 36.),
            Surface::LabSum => (372_f64.min(w - 24.), 200., 64. + 136. * scale, 40.),
            Surface::LabRead => {
                let h = (self.height - 100.).clamp(380., 580.).min(max_height);
                (400_f64.min(w - 16.), h, h, 44.)
            }
            Surface::LabDone => (210., 36., 36., 18.),
            _ => unreachable!("lab_size is only used by lab surfaces"),
        };
        if scale <= 1. {
            return (base.max(96.), normal, radius);
        }
        let done = self.surface == Surface::LabDone;
        let width = (base + 140. * (scale - 1.))
            .min(if done { 400. } else { 560. })
            .min(w - 24.)
            .max(96.);
        if done {
            let height = (13. * scale * 1.4 + 12.).ceil();
            (width, height, height / 2.)
        } else {
            (width, normal.max(accessible).min(max_height), radius)
        }
    }

    /// Fixed content dimensions, independent of the spring, press and peek.
    pub fn size(self) -> (f64, f64, f64) {
        let scale = self.text_scale;
        let (base_w, base_h, accessible_h) = match self.surface {
            Surface::Idle => (124., 32., 32.),
            Surface::Compact => (268. + self.extension, 36., 16. * scale + 12.),
            Surface::Alert => (372., 88., 32. + 56. * scale),
            Surface::Stack => (400., 280., 72. + 88. * scale),
            Surface::Rich => (372., 168., 36. + 132. * scale),
            _ => return self.lab_size(),
        };
        let (width, height) = if self.surface.compact() {
            (base_w, (accessible_h.max(base_h) / 4.).ceil() * 4.)
        } else {
            let cap = if scale > 1. {
                (self.height * 0.6).min(480.)
            } else {
                (self.height * 0.3).min(280.)
            };
            (
                (base_w + 160. * (scale - 1.)).min(560.),
                floor_grid(accessible_h.max(base_h).min(cap)).max(32.),
            )
        };
        (
            floor_grid(width.min(self.available - 52.)).max(96.),
            height,
            radius_at(height),
        )
    }

    pub(super) fn target(self) -> (Shape, f64) {
        let lab = self.surface.lab();
        let floating = self.floating || self.top_reserved || (lab && self.available < 640.);
        let (w, h, radius) = self.size();
        let factor = if self.reduced {
            1.
        } else if self.pressed && self.surface.compact() {
            0.97
        } else if self.peek && self.surface == Surface::LabAlert {
            1.045
        } else if self.peek && self.surface == Surface::Compact {
            1.05
        } else {
            1.
        };
        let width = w * factor;
        let height = h * factor;
        let limit = ((self.canvas_width - width) / 2. - 16.).clamp(0., 128.);
        (
            Shape {
                width,
                height,
                radius: if lab {
                    radius * factor
                } else {
                    radius_at(height)
                },
                ear: if floating { 0. } else { 10. },
                top: if floating { 8. } else { 0. },
                satellite: if self.satellite { 1. } else { 0. },
                shift: if self.reduced {
                    0.
                } else {
                    self.shift.clamp(-limit, limit)
                },
                neck: false,
            },
            limit,
        )
    }
}

type Point = [f64; 2];

// Quantize the original SVG control points exactly where the reference uses
// toFixed(4). Region tessellation keeps the unrounded double coordinates.
fn svg([x, y]: Point) -> [f32; 2] {
    [x, y].map(|n| ((n * 10000.).round() / 10000.) as f32)
}

struct Outline {
    path: PathBuilder,
    rim: Option<PathBuilder>,
    points: Vec<Point>,
    pen: Point,
}

impl Outline {
    fn start(point: Point) -> Self {
        let mut path = PathBuilder::new();
        let [x, y] = svg(point);
        path.move_to(x, y);
        let mut points = Vec::with_capacity(134);
        points.push(point);
        Self {
            path,
            rim: None,
            points,
            pen: point,
        }
    }

    fn line(&mut self, to: Point) {
        let [x, y] = svg(to);
        self.path.line_to(x, y);
        if let Some(rim) = &mut self.rim {
            rim.line_to(x, y);
        }
        self.points.push(to);
        self.pen = to;
    }

    fn curve(&mut self, a: Point, b: Point, end: Point, n: u32) {
        let [[x1, y1], [x2, y2], [x, y]] = [a, b, end].map(svg);
        self.path.cubic_to(x1, y1, x2, y2, x, y);
        if let Some(rim) = &mut self.rim {
            rim.cubic_to(x1, y1, x2, y2, x, y);
        }
        for i in 1..=n {
            let t = f64::from(i) / f64::from(n);
            let s = 1. - t;
            self.points.push([0, 1].map(|axis| {
                s * s * s * self.pen[axis]
                    + 3. * s * s * t * a[axis]
                    + 3. * s * t * t * b[axis]
                    + t * t * t * end[axis]
            }));
        }
        self.pen = end;
    }

    fn corner(&mut self, r: f64, map: impl Fn(f64, f64) -> Point) {
        let a = 0.5_f64.powf(0.25);
        let b = 0.4435901110408307;
        self.curve(
            map(0., b * r),
            map(0., (2. * a - 1.) * r),
            map((1. - a) * r, a * r),
            16,
        );
        self.curve(
            map((2. - 2. * a) * r, r),
            map((1. - b) * r, r),
            map(r, r),
            16,
        );
    }

    fn close(mut self, top: f64) -> (Path, Option<Path>, Vec<Point>) {
        self.path.close();
        for p in &mut self.points {
            p[1] += top;
        }
        let Some(body) = self.path.finish() else {
            unreachable!("a bounded contour always contains at least two cubics");
        };
        (body, self.rim.and_then(PathBuilder::finish), self.points)
    }
}

impl Shape {
    fn contour(self) -> Outline {
        let (w, h, e) = (self.width, self.height, self.ear.max(0.));
        let r = self.radius.min(w / 2.).min(h - e);
        let join = 0.44771525 * e;
        let mut path = if e > 0. {
            let mut p = Outline::start([-e, 0.]);
            p.line([w + e, 0.]);
            // A notch has no visible stroke along the monitor edge.
            let mut rim = PathBuilder::new();
            rim.move_to(svg([w + e, 0.])[0], 0.);
            p.rim = Some(rim);
            p.curve([w + join, 0.], [w, join], [w, e], 16);
            p
        } else {
            let mut p = Outline::start([r, 0.]);
            p.line([w - r, 0.]);
            p.corner(r, |x, y| [w - r + y, x]);
            p
        };
        path.line([w, h - r]);
        path.corner(r, |x, y| [w - x, h - r + y]);
        path.line([r, h]);
        path.corner(r, |x, y| [r - y, h - x]);
        if e > 0. {
            path.line([0., e]);
            path.curve([0., join], [-join, 0.], [-e, 0.], 16);
        } else {
            path.line([0., r]);
            path.corner(r, |x, y| [x, r - y]);
        }
        path
    }

    pub fn satellite_geometry(self) -> (f64, f64) {
        let p = self.satellite.clamp(0., 1.);
        let size = 36. * p;
        (self.width + self.ear + 8. * p - size * (1. - p), size)
    }

    pub fn satellite_box(self, liquid: bool) -> (f64, f64, f64) {
        let (left, size) = self.satellite_geometry();
        if !liquid || self.satellite >= 1. || self.satellite <= 0. {
            return (left, 0., size);
        }
        // Start inside the shoulder, keeping the activity center level as
        // the disc emerges. End at exactly the original Minimal hit target.
        let p = self.satellite;
        let left = self.width + (self.ear + 8.) * p * p - size * (1. - p);
        let top = (self.height.min(36.) - size).max(0.) * 0.5;
        (left, top, size)
    }

    pub fn paths(self) -> Paths {
        self.paths_with_bridge(false)
    }

    /// Keep both the visible bridge and its bounded input polygon on the
    /// same outline. At rest either style has precisely the same geometry.
    pub fn paths_with_bridge(self, liquid: bool) -> Paths {
        let (body, rim, points) = self.contour().close(self.top);
        let mut polygons = vec![points];
        let (x, top, size) = self.satellite_box(liquid);
        let radius = size * 0.5;
        let satellite = if size > 0.1 {
            polygons.push(
                (0..64)
                    .map(|i| {
                        let a = TAU * f64::from(i) / 64.;
                        [
                            x + radius + radius * a.cos(),
                            self.top + top + radius + radius * a.sin(),
                        ]
                    })
                    .collect(),
            );
            PathBuilder::from_circle((x + radius) as f32, (top + radius) as f32, radius as f32)
        } else {
            None
        };
        let p = self.satellite;
        let neck = if liquid {
            self.liquid_neck(x, top, radius).map(|bridge| {
                let (path, _, points) = bridge.close(self.top);
                polygons.push(points);
                path
            })
        } else if self.neck && p > 0.02 && p < 0.98 {
            let (left, right) = (self.width - 14., x + radius);
            let half = (size * 0.4).min(8. * (PI * p).sin());
            let waist = half * 0.22;
            let middle = (left + right) / 2.;
            let upper = [middle, radius - waist];
            let lower = [middle, radius + waist];
            let mut bridge = Outline::start([left, (radius - half).max(0.)]);
            bridge.curve(upper, upper, [right, radius - half], 12);
            bridge.line([right, radius + half]);
            bridge.curve(lower, lower, [left, radius + half], 12);
            let (path, _, points) = bridge.close(self.top);
            polygons.push(points);
            Some(path)
        } else {
            None
        };
        Paths {
            rim: rim.unwrap_or_else(|| body.clone()),
            body,
            satellite,
            neck,
            polygons,
        }
    }

    // Sample the zero contour of a smooth union along the axis of a pair
    // of inscribed discs. The reach follows physical separation, not an
    // elapsed-time tween. A spring reversal retraces the current contour.
    fn liquid_neck(self, x: f64, top: f64, r: f64) -> Option<Outline> {
        if !self.neck || r < 0.5 || self.satellite >= 1. {
            return None;
        }
        let body = (self.height * 0.5).min(self.width * 0.5).min(18.);
        if body <= 0. {
            return None;
        }
        let start = [self.width - body, body];
        let delta = [x + r - start[0], top + r - start[1]];
        let length = delta[0].hypot(delta[1]);
        if length <= r || length + r <= body {
            return None;
        }
        let direction = [delta[0] / length, delta[1] / length];
        let gap = length - body - r;
        // A small emerging satellite has less influence than a full disc.
        // Release tension before the two layers settle independently.
        let reach = (r * 1.65).min(18.) * ((1. - self.satellite) / 0.24).clamp(0., 1.);
        if reach <= 0. || gap >= reach * 0.5 {
            return None;
        }
        let a = body.min((length - r).max(0.)) * 0.58;
        let b = length;
        let axis = |s: f64, n: f64| {
            [
                start[0] + s * direction[0] - n * direction[1],
                (start[1] + s * direction[1] + n * direction[0]).clamp(0., self.height.max(2. * r)),
            ]
        };
        const STEPS: usize = 48;
        let band: [(f64, f64); STEPS + 1] = std::array::from_fn(|i| {
            let s = a + (b - a) * i as f64 / STEPS as f64;
            // Let the contact decay back to each disc's actual contour.
            // A fixed vertical cap would leave a flat ledge at detachment.
            let taper = ((s - a).min(b - s) / (r * 0.7).min((b - a) * 0.28)).clamp(0., 1.);
            let blend = reach * taper * taper * (3. - 2. * taper);
            let (mut lo, mut hi) = (0., body + r + reach);
            for _ in 0..14 {
                let n = (lo + hi) * 0.5;
                let first = s.hypot(n) - body;
                let second = (length - s).hypot(n) - r;
                let contact = (blend - (first - second).abs()).max(0.);
                let distance = first.min(second) - contact * contact / (4. * blend.max(1e-8));
                if distance <= 0. {
                    lo = n;
                } else {
                    hi = n;
                }
            }
            (s, lo)
        });
        let mut outline = Outline::start(axis(a, -band[0].1));
        for &(s, n) in &band[1..] {
            outline.line(axis(s, -n));
        }
        for &(s, n) in band.iter().rev() {
            outline.line(axis(s, n));
        }
        Some(outline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(p: f64) -> Shape {
        Shape {
            width: 268.,
            height: 36.,
            ear: 10.,
            top: 0.,
            radius: 18.,
            shift: 0.,
            satellite: p,
            neck: true,
        }
    }

    #[test]
    fn liquid_bridge_opens_and_releases_on_the_same_spring() {
        let mut connected = 0;
        for i in 0..=100 {
            let shape = sample(f64::from(i) * 0.01);
            let original = shape.paths();
            let liquid = shape.paths_with_bridge(true);
            assert_eq!(liquid.polygons[0], original.polygons[0]);
            if liquid.satellite.is_some() {
                let (x, top, size) = shape.satellite_box(true);
                assert!((liquid.polygons[1][0][0] - x - size).abs() < 1e-10);
                assert!((liquid.polygons[1][0][1] - top - size / 2.).abs() < 1e-10);
                if i == 100 {
                    assert_eq!(liquid.polygons[1], original.polygons[1]);
                }
            }
            if let Some(path) = &liquid.neck {
                connected += 1;
                let points = &liquid.polygons[2];
                assert!(points.len() <= 512);
                assert!(points.iter().all(|[x, y]| x.is_finite()
                    && y.is_finite()
                    && *y >= 0.
                    && *y <= shape.height));
                assert!(f64::from(path.bounds().left()) < shape.width);
                assert!(f64::from(path.bounds().right()) > shape.satellite_box(true).0);
            } else {
                assert!(liquid.polygons.len() <= 2);
            }
        }
        assert!(connected > 20 && connected < 100);
        let mut shape = sample(0.5);
        assert!(shape.paths_with_bridge(true).neck.is_some());
        shape.neck = false;
        assert!(shape.paths_with_bridge(true).neck.is_none());
        assert!(sample(0.).paths_with_bridge(true).neck.is_none());
        assert!(sample(1.).paths_with_bridge(true).neck.is_none());
    }
}
