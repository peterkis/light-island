//! DIP-space vector painter. A single transform stack maps both ink and hit targets.
//! Pixels are premultiplied RGBA, converted to BGRA only at the Win32 boundary.
use crate::{content::Feedback, motion::Layer, state::Action, typeface};
use std::{collections::HashMap, rc::Rc, sync::OnceLock};
use tiny_skia::{self as sk, FillRule, Mask, Paint, Path, PathBuilder, Pixmap, Transform};

pub type Color = u32;
/// A transformed circle is drawn as a fan of triangles. The actual
/// vertices snap independently, including the center, while the varying
/// at each corner is still the original normalized radial vector.
struct Disc {
    center: sk::Point,
    radius: f32,
    vertices: [sk::Point; 8],
}
impl Disc {
    const K: f32 = std::f32::consts::SQRT_2 - 1.;
    const UNIT: [(f32, f32); 8] = [
        (1., -Self::K),
        (1., Self::K),
        (Self::K, 1.),
        (-Self::K, 1.),
        (-1., Self::K),
        (-1., -Self::K),
        (-Self::K, -1.),
        (Self::K, -1.),
    ];
    fn new(x: f64, y: f64, r: f64, origin: (i32, i32)) -> Self {
        let (cx, cy) = (x as f32 + origin.0 as f32, y as f32 + origin.1 as f32);
        let radius = r as f32 + 0.5;
        let round = |p: f32| (p * 256.).round_ties_even() / 256.;
        let center = sk::Point::from_xy(round(cx), round(cy));
        let vertices = Self::UNIT.map(|(x, y)| {
            sk::Point::from_xy(
                round(cx + x * radius) - center.x,
                round(cy + y * radius) - center.y,
            )
        });
        Self {
            center: center - sk::Point::from_xy(origin.0 as f32, origin.1 as f32),
            radius,
            vertices,
        }
    }
    fn coverage(&self, x: f64, y: f64) -> f64 {
        let p = sk::Point::from_xy(x as f32, y as f32) - self.center;
        let (dx, dy) = (p.x.abs(), p.y.abs());
        let rr = dx * dx + dy * dy;
        if rr >= (self.radius + 0.01).powi(2) {
            return 0.;
        }
        if self.radius > 1.01 && rr < (self.radius - 1.01).powi(2) {
            return 1.;
        }
        let i = if dy <= dx * Self::K {
            if p.x >= 0. {
                0
            } else {
                4
            }
        } else if dx <= dy * Self::K {
            if p.y >= 0. {
                2
            } else {
                6
            }
        } else {
            match (p.x >= 0., p.y >= 0.) {
                (true, true) => 1,
                (false, true) => 3,
                (false, false) => 5,
                (true, false) => 7,
            }
        };
        let j = (i + 1) % 8;
        let (a, b) = (self.vertices[i], self.vertices[j]);
        let inv = 1. / (a.x * b.y - a.y * b.x);
        let u = (p.x * b.y - p.y * b.x) * inv;
        let v = (a.x * p.y - a.y * p.x) * inv;
        let x = Self::UNIT[i].0 * u + Self::UNIT[j].0 * v;
        let y = Self::UNIT[i].1 * u + Self::UNIT[j].1 * v;
        f64::from((self.radius * (1. - (x * x + y * y).sqrt())).clamp(0., 1.))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum LayerContent {
    Single,
    Grouped,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    fn intersect(self, b: Self) -> Self {
        let x = self.x.max(b.x);
        let y = self.y.max(b.y);
        Self::new(
            x,
            y,
            (self.x + self.w).min(b.x + b.w) - x,
            (self.y + self.h).min(b.y + b.h) - y,
        )
    }
}
#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}
#[derive(Clone, Default)]
pub struct Ink {
    pub keyboard: bool,
    pub menu: bool,
    pub now: f64,
    pub hover: Option<Action>,
    pub pressed: Option<Action>,
    pub focus: Option<Action>,
    pub scroll: f64,
}

#[derive(Clone)]
struct TransformState {
    sx: f64,
    sy: f64,
    x: f64,
    y: f64,
    a: f64,
    clip: Rect,
    text_clip: Option<Rect>,
    fractional_slot: bool,
    mask: Option<Rc<Mask>>,
    device_origin: (i32, i32),
    isolated: bool,
    deferred_opacity: bool,
    layer_remainder_y: f64,
    graphic_y: f64,
    host_bottom: f64,
    proportional: bool,
    clock: bool,
    lcd: bool,
}
impl TransformState {
    fn matrix(&self) -> Transform {
        Transform::from_row(
            self.sx as f32,
            0.,
            0.,
            self.sy as f32,
            self.x as f32,
            self.y as f32,
        )
    }
    fn map(&self, r: Rect) -> Rect {
        Rect::new(
            self.x + r.x * self.sx,
            self.y + r.y * self.sy,
            r.w * self.sx,
            r.h * self.sy,
        )
    }
    fn color(&self, c: Color) -> sk::Color {
        let [r, g, b, a] = c.to_be_bytes();
        sk::Color::from_rgba8(r, g, b, (a as f64 * self.a).round() as u8)
    }
    fn paint(&self, c: Color) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color(self.color(c));
        paint
    }
}

/// The outer panel is left unfiltered until the presentation backend
/// consumes it. Nested groups are flattened before this boundary. Keeping
/// these source pixels until Present also allows a same-frame CPU retry.
pub(crate) struct Panel {
    pub image: Pixmap,
    pub mask: Option<Rc<Mask>>,
    pub left: i32,
    pub top: f32,
    pub center: (f64, f64),
    pub sigma: f64,
    pub alpha: f64,
}

impl Panel {
    pub(crate) fn fade(alpha: f64) -> [u8; 256] {
        std::array::from_fn(|v| quantize_channel(v as f64 * alpha))
    }

    pub(crate) fn paint(mut self, dst: &mut Pixmap, outer: bool) {
        if self.sigma > 0. {
            if crate::blur::blur_and_fade(&mut self.image, self.sigma, self.center, self.alpha) {
                self.alpha = 1.;
            } else {
                crate::blur::gaussian(&mut self.image, self.sigma);
            }
        }
        // The outer filter pass writes premultiplied bytes before the
        // host clip. Nested groups still mix directly into their parent.
        if outer && self.alpha < 1. {
            let fade = Self::fade(self.alpha);
            for v in self.image.data_mut() {
                *v = fade[*v as usize];
            }
            self.alpha = 1.;
        }
        dst.draw_pixmap(
            0,
            0,
            self.image.as_ref(),
            &sk::PixmapPaint {
                opacity: self.alpha as f32,
                quality: sk::FilterQuality::Bilinear,
                ..Default::default()
            },
            Transform::from_translate(self.left as f32, self.top),
            self.mask.as_deref(),
        );
    }
}

pub struct Canvas {
    pub pixmap: Pixmap,
    pub feedback: Feedback,
    pub ink: Ink,
    pub hits: Vec<(Rect, Action)>,
    dpi: f64,
    host_shift: f64,
    t: TransformState,
    stack: Vec<TransformState>,
    bands: Vec<(std::ops::Range<usize>, f64)>,
}
impl Canvas {
    pub fn new(pixmap: Pixmap, dpi: f64, ink: Ink, feedback: Feedback) -> Self {
        let clip = Rect::new(0., 0., pixmap.width() as f64, pixmap.height() as f64);
        Self {
            pixmap,
            feedback,
            ink,
            hits: vec![],
            dpi,
            host_shift: 0.,
            t: TransformState {
                sx: dpi,
                sy: dpi,
                x: 0.,
                y: 0.,
                a: 1.,
                clip,
                text_clip: None,
                fractional_slot: false,
                mask: None,
                device_origin: (0, 0),
                isolated: false,
                deferred_opacity: false,
                layer_remainder_y: 0.,
                graphic_y: 0.,
                host_bottom: clip.h,
                proportional: false,
                clock: false,
                lcd: false,
            },
            stack: vec![],
            bands: vec![],
        }
    }
    /// An opacity-only compositor pass has its own texture origin.
    /// Its gradient dither and subpixel hairlines use that surface grid
    /// until the layer is promoted back into the window at full opacity.
    pub fn isolate_fade(&mut self, bounds: Rect) {
        let physical = self.t.map(bounds);
        self.t.device_origin = (-(physical.x.round() as i32), -(physical.y.round() as i32));
        self.t.isolated = true;
    }
    /// Retain coverage until the compositor combines it with the group's
    /// opacity. Rounding each factor into its own byte darkens the top
    /// edge of a translating card.
    pub fn clip_band(&mut self, bytes: std::ops::Range<usize>, amount: f64) {
        if self.t.deferred_opacity {
            self.bands.push((bytes, amount));
        } else {
            for ink in &mut self.pixmap.data_mut()[bytes] {
                *ink = (f64::from(*ink) * amount).round() as u8;
            }
        }
    }
    fn flatten_bands(&mut self, first: usize, opacity: f64) {
        let data = self.pixmap.data_mut();
        let normal = Panel::fade(opacity);
        let mut cursor = 0;
        for (range, amount) in self.bands.drain(first..) {
            // The leading and trailing scanlines are emitted in order.
            // Degenerate cells may snap both edges to one row.
            if range.start < cursor {
                continue;
            }
            let coverage = Panel::fade(opacity * amount);
            for v in &mut data[cursor..range.start] {
                *v = normal[*v as usize];
            }
            cursor = range.end;
            for v in &mut data[range] {
                *v = coverage[*v as usize];
            }
        }
        for v in &mut data[cursor..] {
            *v = normal[*v as usize];
        }
    }
    pub fn save(&mut self) {
        self.stack.push(self.t.clone());
    }
    pub fn restore(&mut self) {
        if let Some(t) = self.stack.pop() {
            self.t = t;
        }
    }
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.t.x += dx * self.t.sx;
        self.t.y += dy * self.t.sy;
    }
    /// The swipe transform applies after layout. Keep it separate from
    /// offsets inside the window, including those of temporary layers.
    pub fn position_host(&mut self, x: f64, y: f64, shift: f64) {
        self.translate(x, y);
        self.host_shift = shift;
    }
    pub fn scale(&mut self, sx: f64, sy: f64) {
        self.t.sx *= sx;
        self.t.sy *= sy;
    }
    pub fn alpha(&mut self, opacity: f64) {
        self.t.a *= opacity.clamp(0., 1.);
    }
    /// Clip just a text run using its small scratch surface, avoiding a
    /// full-canvas mask for every digit in a rolling timer.
    pub fn clip_text(&mut self, r: Rect) {
        let device = self.t.map(r);
        // Overflow-hidden text in a swiped host has fractional side
        // coverage, even though glyph baselines stay on whole rows.
        self.t.fractional_slot |= self.host_shift != 0.;
        self.t.text_clip = Some(
            self.t
                .text_clip
                .map_or(device, |previous| previous.intersect(device)),
        );
    }
    pub fn clip_scaled_slot(&mut self, r: Rect) {
        self.clip_text(r);
        self.t.fractional_slot = true;
    }
    /// Layout rounding precedes any temporary transform on a parent layer.
    pub fn layout_pixel(&self, v: f64) -> f64 {
        (v * self.dpi).round() / self.dpi
    }
    pub fn snap_delta_y(&self, y: f64) -> f64 {
        if self.t.sy > 0. {
            (y * self.t.sy).round() / self.t.sy
        } else {
            y
        }
    }
    pub fn scale_factor(&self) -> f64 {
        self.t.sx
    }

    pub fn physical(&self, r: Rect) -> Rect {
        self.t.map(r)
    }
    pub fn layer_remainder_y(&self) -> f64 {
        self.t.layer_remainder_y / self.t.sy
    }
    /// Position a child layer on the physical grid without changing its
    /// scale, the parent clip, or the fractional scroll offset inside it.
    pub fn snap_origin(&mut self, bounds: Rect) {
        let p = self.physical(bounds);
        self.t.x += p.x.round() - p.x;
        self.t.y += p.y.round() - p.y;
    }
    pub fn snap(&self, r: Rect) -> Rect {
        if self.t.sx <= 0. || self.t.sy <= 0. {
            return r;
        }
        let p = self.t.map(r);
        Rect::new(
            (p.x.round() - self.t.x) / self.t.sx,
            (p.y.round() - self.t.y) / self.t.sy,
            ((p.x + p.w).round() - p.x.round()) / self.t.sx,
            ((p.y + p.h).round() - p.y.round()) / self.t.sy,
        )
    }
    pub fn aligned_box(&self, r: Rect) -> Rect {
        if self.t.sx == self.dpi && self.t.sy == self.dpi {
            let mut bounds = self.snap(Rect {
                x: r.x - self.host_shift,
                ..r
            });
            bounds.x += self.host_shift;
            bounds
        } else {
            // The CSS box is rasterized on its own layout grid before a
            // parent scales it. Preserve the parent's fractional origin.
            let x = self.layout_pixel(r.x);
            let y = self.layout_pixel(r.y);
            Rect::new(
                x,
                y,
                self.layout_pixel(r.x + r.w) - x,
                self.layout_pixel(r.y + r.h) - y,
            )
        }
    }
    fn can_place_bitmap(&self) -> bool {
        let dx = self.host_shift * self.dpi;
        self.t.sx == self.dpi
            && self.t.sy == self.dpi
            && self.t.a == 1.
            && (dx - dx.round()).abs() <= 1. / 64.
    }
    pub fn hit(&mut self, r: Rect, a: Action) {
        let b = self.t.map(r).intersect(self.t.clip);
        let s = self.dpi;
        if b.w > 0. && b.h > 0. {
            self.hits
                .push((Rect::new(b.x / s, b.y / s, b.w / s, b.h / s), a));
        }
    }
    /// An axis-aligned clip only has partial coverage along its perimeter.
    /// Keep the physical fraction until it is intersected with the parent mask.
    fn clip_box(&mut self, b: Rect) {
        let w = self.pixmap.width() as usize;
        let h = self.pixmap.height() as usize;
        let mut mask = Mask::new(w as u32, h as u32).expect("existing pixmap dimensions");
        let left = (b.x.floor() as usize).min(w);
        let right = ((b.x + b.w).ceil() as usize).min(w);
        let top = (b.y.floor() as usize).min(h);
        let bottom = ((b.y + b.h).ceil() as usize).min(h);
        let overlap = |i: usize, a: f64, len: f64| {
            ((a + len).min(i as f64 + 1.) - a.max(i as f64)).clamp(0., 1.)
        };
        if right > left {
            for y in top..bottom {
                let vertical = overlap(y, b.y, b.h);
                let data = y * w + left..y * w + right;
                let parent = self.t.mask.as_ref().map(|old| &old.data()[data.clone()]);
                let row = &mut mask.data_mut()[data];
                if let Some(src) = parent {
                    if vertical == 1. {
                        row.copy_from_slice(src);
                    } else {
                        for (dst, v) in row.iter_mut().zip(src) {
                            *dst = quantize_channel(vertical * f64::from(*v));
                        }
                    }
                } else {
                    row.fill(quantize_channel(vertical * 255.));
                }
                for x in [left, right - 1] {
                    let i = x - left;
                    let alpha = parent.map_or(255, |src| src[i]);
                    row[i] = quantize_channel(overlap(x, b.x, b.w) * vertical * f64::from(alpha));
                }
            }
        }
        self.t.mask = Some(Rc::new(mask));
    }
    /// A scaled scroll viewport keeps its fractional edges even though
    /// its inner content is rasterized about a snapped origin.
    pub fn clip_scroller(&mut self, r: Rect) {
        let bounds = self.physical(r);
        if self.t.sx != self.dpi && bounds.w > 0. && bounds.h > 0. {
            self.t.clip = self.t.clip.intersect(bounds);
            self.clip_box(bounds);
        } else {
            self.clip(r);
        }
    }

    pub fn clip(&mut self, r: Rect) {
        self.t.clip = self.t.clip.intersect(self.t.map(r));
        if let Some(path) = round_rect(r, 0.) {
            self.clip_path(&path);
        } else {
            self.t.a = 0.;
        }
    }
    /// The animated SVG clip and the host's overflow clip are independent.
    /// Apply the snapped straight edges to the same mask, so filtered
    /// content cannot paint a fringe outside a transparent side column.
    pub fn clip_host(&mut self, path: &Path, bounds: Rect) {
        let first = self.t.mask.is_none();
        let matrix = self.t.matrix();
        self.clip_path(path);
        let b = self.physical(self.aligned_box(bounds));
        // Restrict ink only. The active silhouette and input gate own
        // pointer admission while an expanded view is being revealed.
        let Some(mask) = self.t.mask.as_mut() else {
            self.t.a = 0.;
            return;
        };
        let w = mask.width() as usize;
        let h = mask.height() as usize;
        // A swipe translates the already-snapped overflow box. Retain
        // its two partial columns so the curved mask alone determines
        // their coverage. At rest keep the original whole-pixel clip.
        let (start, end) = if self.host_shift != 0. {
            (b.x.floor(), (b.x + b.w).ceil())
        } else {
            (b.x.round(), (b.x + b.w).round())
        };
        let left = (start as usize).min(w);
        let right = (end as usize).clamp(left, w);
        let top = (b.y.round() as usize).min(h);
        let bottom = ((b.y + b.h).round() as usize).clamp(top, h);
        self.t.host_bottom = bottom as f64;
        let data = Rc::make_mut(mask).data_mut();
        if first {
            clip_walls(data, path, matrix, w);
        }
        data[..w * top].fill(0);
        data[w * bottom..].fill(0);
        for row in data[w * top..w * bottom].chunks_exact_mut(w) {
            row[..left].fill(0);
            row[right..].fill(0);
        }
    }
    pub fn clip_path(&mut self, path: &Path) {
        let Some(mut mask) = Mask::new(self.pixmap.width(), self.pixmap.height()) else {
            return;
        };
        mask.fill_path(path, FillRule::Winding, true, self.t.matrix());
        if let Some(old) = self.t.mask.as_ref() {
            for (a, b) in mask.data_mut().iter_mut().zip(old.data()) {
                *a = ((*a as u16 * *b as u16 + 127) / 255) as u8;
            }
        }
        self.t.mask = Some(Rc::new(mask));
    }
    pub fn path(&mut self, path: &Path, color: Color) {
        self.fill(path, &self.t.paint(color));
    }
    fn fill(&mut self, path: &Path, paint: &Paint<'_>) {
        self.pixmap.fill_path(
            path,
            paint,
            FillRule::Winding,
            self.t.matrix(),
            self.t.mask.as_deref(),
        );
    }
    fn brush(&mut self, color: Color) -> crate::strokes::Brush<'_> {
        crate::strokes::Brush::new(
            &mut self.pixmap,
            self.t.mask.as_deref(),
            self.t.matrix(),
            self.t.color(color),
            self.t.device_origin,
        )
        .isolated(self.t.isolated)
    }
    fn outline(&mut self, path: &Path, width: f64, color: Color) {
        self.brush(color).outline(path, width);
    }
    /// Restore the fractional translation of fills and icons in a saved
    /// layer. Text and control geometry retain the hinted layout origin.
    pub fn set_graphic_offset_y(&mut self, y: f64) {
        self.t.graphic_y = y;
    }
    pub fn graphic_offset_y(&self) -> f64 {
        self.t.graphic_y
    }
    pub fn rect(&mut self, mut r: Rect, radius: f64, color: Color) {
        r.y += self.t.graphic_y;
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        if self.t.sx == self.t.sy && self.t.sx > 0. && (radius > 0. || self.t.sx != self.dpi) {
            self.rounded_fill(self.t.map(r), radius * self.t.sx, color);
        } else if let Some(p) = round_rect(r, radius) {
            self.path(&p, color);
        }
    }

    pub fn coverage_rect(&mut self, bounds: Rect, color: Color) {
        self.rounded_fill(self.t.map(bounds), 0., color);
    }

    // A rounded CSS fill has a one-physical-pixel coverage ramp. Integrate
    // in device space, including parent clip coverage, before source-over.
    fn rounded_fill(&mut self, r: Rect, radius: f64, color: Color) {
        self.rounded_ink(r, radius, color, 0.);
    }
    /// CSS specifies the outer radius. Keep the border entirely inside the box.
    pub fn border(&mut self, r: Rect, radius: f64, color: Color, width: f64) {
        if width > 0. && self.t.sx > 0. {
            self.rounded_ink(self.t.map(r), radius * self.t.sx, color, width * self.t.sx);
        }
    }
    fn rounded_ink(&mut self, r: Rect, radius: f64, color: Color, stroke: f64) {
        let (w, h) = (self.pixmap.width() as usize, self.pixmap.height() as usize);
        let max_radius = r.w.min(r.h) * 0.5;
        if max_radius <= 0. {
            return;
        }
        let radius = radius.clamp(0., max_radius);
        let [red, green, blue, alpha] = color.to_be_bytes();
        let paint = premultiplied(red, green, blue, alpha);
        let mask = self.t.mask.as_ref().map(|m| m.data());
        let pixels = self.pixmap.data_mut();
        let circle = r.w == r.h && radius == max_radius;
        let (cx, cy) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let fan = (circle
            && stroke == 0.
            && ((cx * 2.).fract() != 0. || (cy * 2.).fract() != 0. || (radius * 2.).fract() != 0.))
            .then(|| Disc::new(cx, cy, radius, self.t.device_origin));
        for y in (r.y - 0.5).floor() as usize..((r.y + r.h + 0.5).ceil() as usize).min(h) {
            let py = y as f64 + 0.5;
            let dy = (py - cy).abs() - r.h * 0.5 + radius;
            for x in (r.x - 0.5).floor() as usize..((r.x + r.w + 0.5).ceil() as usize).min(w) {
                let px = x as f64 + 0.5;
                let dx = (px - cx).abs() - r.w * 0.5 + radius;
                let coverage = if let Some(fan) = &fan {
                    fan.coverage(px, py)
                } else if circle && stroke == 0. {
                    crate::silhouette::circle_coverage(radius, dx, dy)
                } else if stroke == 0. && dx.max(dy) <= radius - 0.5 && dx.min(dy) <= 0. {
                    1.
                } else {
                    let corner = (dx.max(0.).powi(2) + dy.max(0.).powi(2)).sqrt();
                    let distance = corner + dx.max(dy).min(0.) - radius;
                    let mut v = (0.5 - distance).clamp(0., 1.);
                    if stroke > 0. {
                        v -= (0.5 - distance - stroke).clamp(0., 1.);
                    }
                    // The scaled rectangle mask has eight bits of coverage.
                    if radius < max_radius && self.t.sx != self.dpi {
                        (v * 255.).round() / 255.
                    } else {
                        v
                    }
                };
                if coverage == 0. {
                    continue;
                }
                let index = y * w + x;
                let amount = coverage * self.t.a * mask.map_or(1., |m| f64::from(m[index]) / 255.);
                // Coverage attenuates the premultiplied source. The byte
                // alpha left after that step also controls the destination.
                let source = covered_paint(paint, amount);
                let pixel = &mut pixels[index * 4..][..4];
                if source[3] == 255 {
                    pixel.copy_from_slice(&source);
                } else if source[3] != 0 {
                    let keep = u16::from(255 - source[3]);
                    for (dst, src) in pixel.iter_mut().zip(source) {
                        *dst = src + ((u16::from(*dst) * keep + 127) / 255) as u8;
                    }
                }
            }
        }
    }
    pub fn stroke(&mut self, r: Rect, radius: f64, width: f64, color: Color) {
        if let Some(p) = round_rect(r, radius) {
            self.outline(&p, width, color);
        }
    }
    pub fn satellite(&mut self, r: Rect) {
        let p = self.t.map(r);
        crate::silhouette::satellite(&mut self.pixmap, p.x, p.y, p.w, self.t.a);
    }
    pub fn circle(&mut self, x: f64, y: f64, r: f64, color: Color) {
        self.rect(Rect::new(x - r, y - r, 2. * r, 2. * r), r, color);
    }
    /// A menu marker has flat ends and a pointed join. Its center is
    /// anchored to the trailing edge of the control at every zoom level.
    pub fn menu_arrow(&mut self, r: Rect, color: Color) {
        let x = (r.x + r.w - 9.) as f32;
        let y = (r.y + r.h / 2.) as f32;
        // A flat, whole-pixel marker uses a transparent vector export.
        // Keep continuous path coverage at each intermediate scale.
        let center = self.physical(Rect::new(x.into(), y.into(), 0., 0.));
        if color == 0xffffffff
            && self.dpi == 1.
            && self.can_place_bitmap()
            && center.x.fract() == 0.
            && center.y.fract() == 0.
        {
            static ARROW: OnceLock<Option<Pixmap>> = OnceLock::new();
            if let Some(icon) = ARROW
                .get_or_init(|| Pixmap::decode_png(include_bytes!("../assets/menu-arrow.png")).ok())
            {
                self.place_icon(
                    Rect::new(f64::from(x) - 7., f64::from(y) - 7., 14., 14.),
                    icon,
                );
                return;
            }
        }
        let mut path = PathBuilder::new();
        path.move_to(x - 4., y - 2.);
        path.line_to(x, y + 2.);
        path.line_to(x + 4., y - 2.);
        if let Some(arrow) = path.finish() {
            self.brush(color).miter(&arrow, 2.);
        }
    }
    /// Lucide's two-segment check, with the animated dash in viewBox units.
    pub fn check(&mut self, bounds: Rect, distance: f64, color: Color) {
        self.save();
        self.translate(bounds.x, bounds.y);
        self.scale(bounds.w / 24., bounds.h / 24.);
        self.brush(color).check(distance);
        self.restore();
    }
    pub fn progress(
        &mut self,
        kind: crate::icon_atlas::Ring,
        bounds: Rect,
        fraction: f64,
        color: Color,
        residual_y: f64,
    ) {
        use crate::icon_atlas::Ring;
        // An SVG snaps its viewport, then fits its viewBox uniformly.
        // Animated parent transforms retain their original fractional scale.
        let b = self.aligned_box(bounds);
        let side = b.w.min(b.h);
        let x = b.x + 0.5 * b.w;
        // Keep the moving vector on its continuous center even when the
        // countdown label in the same layer uses a hinted baseline.
        let y = b.y + 0.5 * b.h + residual_y;
        let (radius, stroke, track, dash) = match kind {
            Ring::Timer => (18. * side / 44., 2.5 * side / 44., 0xffffff2e, 1.),
            Ring::Countdown => (
                15. * side / 36.,
                3. * side / 36.,
                0xffffff29,
                94.2 / (15. * std::f64::consts::TAU),
            ),
        };
        let ratio = fraction.clamp(0., 1.) * dash;
        if self.can_place_bitmap() && self.dpi == 1. && b.w == b.h && residual_y.abs() < 1. / 64. {
            if let Some(icon) =
                self.feedback
                    .icon_phase
                    .ring(kind, side.round() as u32, color, fraction)
            {
                if crate::strokes::closed_ring(radius as f32, ratio) {
                    self.place_icon(b, icon);
                    return;
                }
            }
        }
        self.brush(track).ring(x, y, radius, stroke, 1., false);
        self.brush(color).ring(x, y, radius, stroke, ratio, true);
    }
    /// A two-stop, opaque CSS gradient in sRGB. The phase of the quantizer
    /// is tied to the physical render target, even inside a child layer.
    pub fn gradient(&mut self, r: Rect, radius: f64, angle: f64, from: Color, to: Color) {
        let mut r = self
            .t
            .map(if self.t.sx == self.dpi && self.t.sy == self.dpi {
                self.snap(r)
            } else {
                r
            });
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        r.y += self.t.graphic_y * self.t.sy;
        let (sx, cy) = angle.to_radians().sin_cos();
        let distance = sx.abs() * r.w + cy.abs() * r.h;
        if distance <= 0. {
            return;
        }
        let radius = (radius * self.t.sx).min(r.w * 0.5).min(r.h * 0.5);
        let (a, b) = (from.to_be_bytes(), to.to_be_bytes());
        let (w, h) = (self.pixmap.width() as usize, self.pixmap.height() as usize);
        let mask = self.t.mask.as_ref().map(|m| m.data());
        let pixels = self.pixmap.data_mut();
        let (x0, y0) = self.t.device_origin;
        for j in r.y.floor() as usize..((r.y + r.h).ceil() as usize).min(h) {
            let py = j as f64 + 0.5 - r.y;
            let dy = (radius - py).max(py - r.h + radius).max(0.);
            for i in r.x.floor() as usize..((r.x + r.w).ceil() as usize).min(w) {
                let px = i as f64 + 0.5 - r.x;
                let dx = (radius - px).max(px - r.w + radius).max(0.);
                let cover = (radius + 0.5 - dx.hypot(dy)).clamp(0., 1.);
                let index = j * w + i;
                let alpha = cover * self.t.a * mask.map_or(1., |m| f64::from(m[index]) / 255.);
                // Sample just inside the forward stop, then dither the
                // interpolated colour. Quantize once, after edge coverage.
                let t = (((px - 0.5 * r.w) * sx - (py - 0.5 * r.h) * cy) / distance + 0.5 + 1e-5)
                    .clamp(0., 1.);
                let bias = gradient_dither(i as i32 + x0, j as i32 + y0);
                for (k, dst) in pixels[4 * index..][..4].iter_mut().enumerate() {
                    let ink = if k == 3 {
                        255.
                    } else {
                        let v = f64::from(a[k]) * (1. - t) + f64::from(b[k]) * t;
                        (v + bias).clamp(0., 255.)
                    };
                    *dst = quantize_channel(f64::from(*dst) * (1. - alpha) + ink * alpha);
                }
            }
        }
    }
    fn place_icon(&mut self, bounds: Rect, icon: &Pixmap) {
        let p = self.physical(bounds);
        self.pixmap.draw_pixmap(
            p.x.round() as i32,
            p.y.round() as i32,
            icon.as_ref(),
            &sk::PixmapPaint::default(),
            Transform::identity(),
            self.t.mask.as_deref(),
        );
    }
    pub fn lab_mark(&mut self, r: Rect) -> bool {
        if !self.can_place_bitmap()
            || self.dpi != 1.
            || self.t.graphic_y != 0.
            || r.w != 20.
            || r.h != 20.
        {
            return false;
        }
        let bounds = self.aligned_box(r);
        let p = self.physical(bounds);
        let Some(icon) = crate::icon_atlas::lab_mark(
            p.x.round() as i32 + self.t.device_origin.0,
            p.y.round() as i32 + self.t.device_origin.1,
        ) else {
            return false;
        };
        self.place_icon(bounds, icon);
        true
    }
    pub fn source_plate(&mut self, r: Rect, color: Color) {
        self.save();
        // The CSS background is bounded by both the rectangle and its
        // rounded path. A swipe exposes their overlapping edge columns.
        if self.host_shift != 0. {
            self.clip_box(self.physical(r));
        }
        self.translate(r.x, r.y);
        self.brush(color).squircle(r.w as f32);
        self.restore();
    }
    pub fn source_mark(&mut self, name: &str, r: Rect, color: Color) -> bool {
        if !self.can_place_bitmap() || self.dpi != 1. || r.w != r.h {
            return false;
        }
        let Some(icon) = self.feedback.icon_phase.mark(name, r.w as u32, color) else {
            return false;
        };
        if r.w != f64::from(icon.width()) {
            return false;
        }
        self.place_icon(self.aligned_box(r), icon);
        true
    }
    pub fn icon(&mut self, name: &str, r: Rect, width: f64, color: Color) {
        let mut r = self.aligned_box(r);
        r.y += self.t.graphic_y;
        // A subpixel translation needs the original vector path. Avoid a
        // rasterization change on the last sixteenth of a physical pixel.
        if self.can_place_bitmap() && (self.t.graphic_y * self.t.sy).abs() <= 1. / 16. {
            let b = self.physical(r);
            let size = b.w.round() as u32;
            if b.h.round() as u32 == size {
                let phase = if self.dpi == 1. {
                    self.feedback.icon_phase
                } else {
                    crate::icon_atlas::IconPhase::Direct
                };
                if let Some(layers) = phase.glyph(name, size, width, color) {
                    for layer in layers {
                        self.place_icon(r, layer);
                    }
                    return;
                }
            }
        }
        if let Some(path) = icons().get(name) {
            self.save();
            self.translate(r.x, r.y);
            self.scale(r.w / 24., r.h / 24.);
            // Lucide 0.468.0 keeps native <line> elements in two symbols.
            let svg_lines = matches!(name, "timer" | "phone-forwarded");
            self.brush(color).icon(path, width, svg_lines);
            self.restore();
        }
    }
    /// Request per-channel coverage within this saved opaque card layer.
    /// Partially transparent destination pixels still get a neutral mask.
    pub fn lcd(&mut self) {
        self.t.lcd = true;
    }
    pub fn proportional_numbers(&mut self) {
        self.t.proportional = true;
    }
    pub fn clock_figures(&mut self) {
        self.t.clock = self.t.sx == self.dpi && self.t.sy == self.dpi;
    }
    pub fn measure(&self, s: &str, size: f64, weight: u16) -> f64 {
        self.measure_tracked(s, size, weight, 0.)
    }
    pub fn measure_tracked(&self, s: &str, size: f64, weight: u16, spacing: f64) -> f64 {
        typeface::measure(s, size, weight, spacing, self.t.proportional)
    }
    pub fn text(&mut self, s: &str, r: Rect, size: f64, weight: u16, color: Color, align: Align) {
        self.tracked_text(s, r, size, weight, color, align, 0.);
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "mirror the text drawing primitive with optional letter spacing"
    )]
    pub fn tracked_text(
        &mut self,
        s: &str,
        r: Rect,
        size: f64,
        weight: u16,
        color: Color,
        align: Align,
        spacing: f64,
    ) {
        let box_ = self.t.map(r);
        let b = box_.intersect(self.t.clip);
        if b.w <= 0.
            || b.h <= 0.
            || s.is_empty()
            || self.t.a <= 0.
            || box_.w > 16384.
            || box_.h > 4096.
        {
            return;
        }
        let (width, height) = (box_.w.ceil() as u32 + 2, box_.h.ceil() as u32 + 2);
        let rows = if s.chars().nth(1).is_some() { 2 } else { 1 };
        let Some(mut p) = Pixmap::new(width, height * rows) else {
            return;
        };
        let left = box_.x.floor() - 1.;
        let top = box_.y.floor() - 1.;
        let local = Rect::new(box_.x - left, box_.y - top, box_.w, box_.h);
        let style = typeface::Style {
            // Shape scaled lines at their full precision. Rounding the em
            // before DirectWrite computes advances shifts later glyphs.
            size: if self.t.sy == self.dpi {
                typeface::raster_size(size * self.t.sy)
            } else {
                (size * self.t.sy).max(1. / 16.)
            },
            weight,
            align,
            tracking: spacing * self.t.sx,
            proportional: self.t.proportional,
            baseline: (self.t.sy != self.dpi && self.t.sy > 0.)
                .then_some(((r.y + r.h * 0.5) * self.dpi, self.t.sy / self.dpi)),
        };
        let drawn = if self.t.clock {
            self.feedback.clock_glyphs.raster(&mut p, s, style, local)
        } else {
            typeface::raster(&mut p, s, style, local)
        };
        if !drawn {
            return;
        }
        let [red, green, blue, alpha] = color.to_be_bytes();
        let table = glyph_coverage(red, green, blue);
        let lcd = self
            .t
            .lcd
            .then(|| [red, green, blue].map(|v| glyph_coverage(v, v, v)));
        // Quantize the premultiplied solid paint before the glyph mask.
        // Rounding after multiplication by coverage darkens translucent ink.
        let premul = premultiplied(red, green, blue, alpha);
        // The glyph mask and the opacity of the enclosing layer are
        // quantized independently. Combining the two before rounding the
        // glyph changes the edge brightness during a timer flash.
        let opacity = (self.t.a * 255.).round() / 255.;
        let shade = |mask: f64| {
            let pixel = covered_paint(premul, mask);
            if opacity == 1. {
                pixel
            } else {
                pixel.map(|c| quantize_channel(f64::from(c) * opacity))
            }
        };
        let coverage = |rgb: &[u8]| {
            let sum = usize::from(rgb[0]) + usize::from(rgb[1]) + usize::from(rgb[2]);
            f64::from(table[sum / 3]) / 255.
        };
        let (a, b) = p.data_mut().split_at_mut((width * height * 4) as usize);
        let mut overlapping = false;
        for (i, pixel) in a.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if let Some(tables) = lcd {
                let x = left as i32 + (i % width as usize) as i32;
                let y = top as i32 + (i / width as usize) as i32;
                if let Some(bg) = self
                    .pixmap
                    .pixel(x as u32, y as u32)
                    .filter(|p| p.alpha() == 255)
                {
                    // WIC stores BGR. Correct each channel separately on
                    // opaque backgrounds, then composite in drawing order.
                    let base = [bg.red(), bg.green(), bg.blue()];
                    let masks = [pixel[2], pixel[1], pixel[0]];
                    for k in 0..3 {
                        let blend = |dst: u8, mask: u8| {
                            let coverage = tables[k][usize::from(mask)];
                            lcd_over(dst, premul[k], alpha, coverage, k == 1, opacity)
                        };
                        pixel[k] = blend(base[k], masks[k]);
                        if !b.is_empty() {
                            pixel[k] = blend(pixel[k], b[4 * i + 2 - k]);
                        }
                    }
                    pixel[3] = 255;
                    if !b.is_empty() {
                        b[i * 4..i * 4 + 4].fill(0);
                    }
                    continue;
                }
            }
            let front = coverage(pixel);
            let back = if b.is_empty() {
                0.
            } else {
                coverage(&b[i * 4..])
            };
            // DirectWrite places alternate glyphs in the second scratch row.
            // When fringes overlap, the right glyph's leading edge covers
            // more blue than red subpixels in WIC's BGR mask. Composite the
            // two glyphs in spatial order, quantizing after each source-over.
            let (first, second) = if front == 0. || (back > 0. && pixel[0] > pixel[2]) {
                (back, front)
            } else {
                (front, back)
            };
            pixel.copy_from_slice(&shade(first));
            if !b.is_empty() {
                let extra = &mut b[i * 4..i * 4 + 4];
                if second > 0. {
                    overlapping = true;
                    extra.copy_from_slice(&shade(second));
                } else {
                    extra.fill(0);
                }
            }
        }
        for layer in [a, b].into_iter().take(if overlapping { 2 } else { 1 }) {
            if let Some(clip) = self.t.text_clip {
                let bound = |px: f64| {
                    let value = (px - left).clamp(0., f64::from(width));
                    if self.t.fractional_slot {
                        value
                    } else {
                        value.round()
                    }
                };
                let lo = bound(clip.x);
                let hi = bound(clip.x + clip.w);
                if lo >= hi || clip.h <= 0. {
                    return;
                }
                for (j, row) in layer.chunks_exact_mut(width as usize * 4).enumerate() {
                    let y = top + j as f64 + 0.5;
                    if y < clip.y || y >= clip.y + clip.h {
                        row.fill(0);
                    } else {
                        clip_glyph_row(row, lo, hi);
                    }
                }
            }
            let Some(image) = sk::PixmapRef::from_bytes(layer, width, height) else {
                return;
            };
            self.pixmap.draw_pixmap(
                left as i32,
                top as i32,
                image,
                &sk::PixmapPaint::default(),
                Transform::identity(),
                self.t.mask.as_deref(),
            );
        }
    }

    /// Flatten overlapping children once, without allocating the whole desktop canvas
    /// for each staggered element. Even transparent groups must run layout and hit tests.
    pub fn group(&mut self, r: Rect, opacity: f64, paint: impl FnOnce(&mut Self)) {
        if opacity >= 1. {
            paint(self);
        } else {
            let layer = Layer {
                opacity: (opacity * 255.).round() / 255.,
                ..Layer::default()
            };
            self.layer(layer, r, LayerContent::Grouped, paint);
        }
    }

    /// Non-text elements are rasterized on the child layer's pixel grid.
    /// Keep the fractional translation until the combined layer is sampled.
    /// Text instead uses its hinted baseline in the original coordinate space.
    pub fn graphic_group(&mut self, bounds: Rect, opacity: f64, paint: impl FnOnce(&mut Self)) {
        if opacity <= 0. || opacity >= 1. {
            self.group(bounds, opacity, paint);
            return;
        }
        let p = self.physical(bounds);
        // Unscaled paper artwork already resolves its horizontal CSS
        // position on the layout grid. Only its entrance moves vertically.
        let dx = if self.t.sx == self.dpi {
            0.
        } else {
            p.x - p.x.round()
        };
        let dy = p.y - p.y.round();
        let first = self.hits.len();
        self.save();
        self.t.x -= dx;
        self.t.y -= dy;
        let layer = Layer {
            opacity: (opacity * 255.).round() / 255.,
            ..Layer::default()
        };
        let group = self.panel(layer, bounds, LayerContent::Grouped, paint);
        self.restore();
        for (hit, _) in &mut self.hits[first..] {
            hit.x += dx / self.dpi;
            hit.y += dy / self.dpi;
        }
        if let Some(mut panel) = group {
            crate::blur::translate(&mut panel.image, (dx, dy), panel.alpha);
            panel.alpha = 1.;
            panel.paint(&mut self.pixmap, false);
        }
    }

    pub fn layer(
        &mut self,
        layer: Layer,
        r: Rect,
        content: LayerContent,
        paint: impl FnOnce(&mut Self),
    ) {
        if let Some(panel) = self.panel(layer, r, content, paint) {
            panel.paint(&mut self.pixmap, false);
        }
    }
    pub(crate) fn panel(
        &mut self,
        layer: Layer,
        r: Rect,
        content: LayerContent,
        paint: impl FnOnce(&mut Self),
    ) -> Option<Panel> {
        let Layer {
            opacity,
            scale,
            y,
            blur,
        } = layer;
        self.save();
        // Pure translations can move an already rasterized layer. With
        // a scale, rasterize directly at the target device resolution.
        let translate_y = if scale == 1. {
            self.t.sy * y
        } else {
            self.translate(r.x + r.w / 2., r.y + y);
            self.scale(scale, scale);
            self.translate(-r.x - r.w / 2., -r.y);
            0.
        };
        let mapped = self.t.map(r);
        let pad = (4. * blur * self.t.sy).ceil() + 2.;
        // Keep filter input outside the visible bounds within its blur radius.
        let halo = if blur > 0. { pad } else { 0. };
        let left = (mapped.x - pad)
            .floor()
            .clamp(-halo, self.pixmap.width() as f64);
        let top = (mapped.y - pad)
            .floor()
            .clamp(-halo, self.pixmap.height() as f64);
        let right = (mapped.x + mapped.w + pad)
            .ceil()
            .min(self.pixmap.width() as f64 + halo);
        let bottom = (mapped.y + mapped.h + pad)
            .ceil()
            .min(self.pixmap.height() as f64 + halo);
        let Some(mut parent) =
            Pixmap::new((right - left).max(1.) as u32, (bottom - top).max(1.) as u32)
        else {
            self.restore();
            return None;
        };
        std::mem::swap(&mut parent, &mut self.pixmap);
        let mask = self.t.mask.take();
        self.t.x -= left;
        self.t.y -= top;
        self.t.device_origin.0 += left as i32;
        self.t.device_origin.1 += top as i32;
        // A pure translation is sampled at the nearest row by tiny-skia.
        // Only an actual offscreen layer can introduce a residual offset.
        self.t.layer_remainder_y += translate_y - translate_y.round();
        self.t.clip.x -= left;
        self.t.clip.y -= top;
        self.t.host_bottom -= top;
        if let Some(clip) = &mut self.t.text_clip {
            clip.x -= left;
            clip.y -= top;
        }
        let first = self.hits.len();
        let mark = self.bands.len();
        self.t.deferred_opacity = opacity > 0. && opacity < 1. && blur == 0.;
        paint(self);
        let opacity = if self.bands.len() > mark {
            self.flatten_bands(mark, opacity);
            1.
        } else {
            opacity
        };
        for (hit, _) in &mut self.hits[first..] {
            hit.x += left / self.dpi;
            hit.y += (top + translate_y) / self.dpi;
        }
        if opacity <= 0. {
            self.pixmap = parent;
            self.restore();
            return None;
        }
        let result = {
            let sigma = if blur > 0.01 { blur * self.t.sy } else { 0. };
            let center = if sigma > 0. {
                // The shell clips an expanding panel before all its rows fit.
                // Include the filter's support below that clip, then center
                // the sampling grid on this visible source in scratch pixels.
                let cy = filter_center_y(mapped, top, self.t.host_bottom, translate_y, sigma);
                let cy = if content == LayerContent::Single && crate::blur::single_reduction(sigma)
                {
                    let start = (mapped.y + translate_y).floor() - top - translate_y.round();
                    tile_center_y(&self.pixmap, start, cy)
                } else {
                    cy
                };
                // A swiped host moves its raster footprint off the
                // centered layout grid. Include both partial edge columns.
                let cx = if self.host_shift != 0. {
                    (mapped.x.floor() + (mapped.x + mapped.w).ceil()) * 0.5
                } else {
                    (mapped.x + mapped.w * 0.5).round()
                };
                (cx - left, cy)
            } else {
                (0., 0.)
            };
            Panel {
                image: std::mem::replace(&mut self.pixmap, parent),
                mask,
                left: left as i32,
                top: (top + translate_y) as f32,
                center,
                sigma,
                alpha: opacity.min(1.),
            }
        };
        self.restore();
        Some(result)
    }
}

// Replace the four vertical subpixel samples on the straight body
// walls by the continuous coverage of the edge column. Corners remain
// with the curve rasterizer. The overflow clip still owns whole columns.
fn clip_walls(data: &mut [u8], path: &Path, t: Transform, w: usize) {
    let mut prev = sk::Point::zero();
    for segment in path.segments() {
        let next = match segment {
            sk::PathSegment::MoveTo(p)
            | sk::PathSegment::QuadTo(_, p)
            | sk::PathSegment::CubicTo(_, _, p) => p,
            sk::PathSegment::LineTo(p) => {
                if prev.x == p.x && prev.y != p.y {
                    let x = f64::from(t.tx) + f64::from(p.x) * f64::from(t.sx);
                    let y1 = f64::from(t.ty) + f64::from(prev.y.min(p.y)) * f64::from(t.sy);
                    let y2 = f64::from(t.ty) + f64::from(prev.y.max(p.y)) * f64::from(t.sy);
                    if x >= 0. && x < w as f64 && x.fract() != 0. {
                        let amount = if p.y > prev.y {
                            x.fract()
                        } else {
                            1. - x.fract()
                        };
                        let alpha = (255. * amount).round() as u8;
                        for y in y1.ceil() as usize..(y2.floor() as usize).min(data.len() / w) {
                            data[y * w + x as usize] = alpha;
                        }
                    }
                }
                p
            }
            sk::PathSegment::Close => break,
        };
        prev = next;
    }
}

/// The slot follows the scale spring, but its baseline stays on a whole
/// scanline. Scale the premultiplied coverage only at the two horizontal
/// limits. A narrow slot can have both limits inside the same pixel.
fn clip_glyph_row(row: &mut [u8], left: f64, right: f64) {
    let start = left.floor() as usize;
    let end = right.ceil() as usize;
    row[..4 * start].fill(0);
    row[4 * end..].fill(0);
    let mut attenuate = |index: usize, coverage: f64| {
        for v in &mut row[4 * index..4 * index + 4] {
            *v = (f64::from(*v) * coverage).round() as u8;
        }
    };
    if end == start + 1 {
        attenuate(start, right - left);
    } else {
        if left.fract() != 0. {
            attenuate(start, 1. - left.fract());
        }
        if right.fract() != 0. {
            attenuate(end - 1, right.fract());
        }
    }
}

/// The filter grid is centered on the translated, clipped device bounds.
/// The parent applies the integral row displacement when compositing, so
/// remove it once when returning the center in scratch coordinates.
fn filter_center_y(mapped: Rect, top: f64, clip_bottom: f64, dy: f64, sigma: f64) -> f64 {
    let start = (mapped.y + dy).floor() - top;
    let end = ((mapped.y + mapped.h + dy).ceil() - top).min(clip_bottom + (3. * sigma).ceil());
    (start + end) * 0.5 - dy.round()
}

/// For a single raster layer the original compositor omits an empty
/// trailing tile from the filter input. Preserve the one-row sampling
/// border. Only the sampling origin changes, never the backing buffer,
/// clip, shared silhouette, or hit bounds.
fn tile_center_y(image: &Pixmap, start: f64, center: f64) -> f64 {
    const TILE_ROWS: usize = 256;
    let height = (2. * (center - start)) as usize;
    let full_rows = height / TILE_ROWS * TILE_ROWS;
    if full_rows == 0 || full_rows == height || start < 0. {
        return center;
    }
    let edge = start as usize + full_rows;
    if edge > image.height() as usize {
        return center;
    }
    let stride = image.width() as usize * 4;
    if image.data()[(edge - 1) * stride..].iter().all(|&v| v == 0) {
        start + full_rows as f64 * 0.5
    } else {
        center
    }
}

fn premultiplied(r: u8, g: u8, b: u8, alpha: u8) -> [u8; 4] {
    [r, g, b, 255].map(|v| ((u16::from(v) * u16::from(alpha) + 127) / 255) as u8)
}

fn covered_paint(paint: [u8; 4], coverage: f64) -> [u8; 4] {
    if coverage == 1. {
        paint
    } else {
        paint.map(|v| quantize_channel(f64::from(v) * coverage))
    }
}

/// Model the transfer from normalized render-target colour to a byte.
/// Isolated gradient probes on the reference device match truncating the
/// normalized significand to 14 fraction bits before conversion to UNORM8.
/// Arguments are in byte units, with fractional coverage still intact.
pub(crate) fn quantize_channel(value: f64) -> u8 {
    let normalized = (value / 255.) as f32;
    let truncated = f32::from_bits(normalized.to_bits() & !((1 << (23 - 14)) - 1));
    (truncated * 255.).round() as u8
}

// Interleave the bottom three bits from each axis in reverse order. The
// 8 x 8 ordered dither is centered and never shifts a solid byte value.
pub(crate) fn gradient_dither(x: i32, y: i32) -> f64 {
    let mut position = 0;
    for bit in 0..3 {
        position = (position << 2) | ((y >> bit) & 1) << 1 | ((x >> bit) & 1);
    }
    ((f64::from(position) + 0.5) * 255. / 64.).round() / 255. - 0.5
}

// The LCD mask packs red and blue into five bits, green into six. Expand
// each lane back to a byte before rounding source and alpha independently.
fn lcd_over(dst: u8, ink: u8, alpha: u8, coverage: u8, green: bool, opacity: f64) -> u8 {
    let mask = if green {
        (coverage & 0xfc) | (coverage >> 6)
    } else {
        (coverage & 0xf8) | (coverage >> 5)
    };
    let amount = (f64::from(mask) * opacity).round() as u16;
    let mul = |a: u8, b| (u16::from(a) * b + 127) / 255;
    (mul(ink, amount) + mul(dst, 255 - mul(alpha, amount))) as u8
}

// Precompute the sRGB transfer per ink intensity. An opaque BGR scratch
// target is used only for measuring coverage; its colors never reach the DIB.
fn glyph_coverage(r: u8, g: u8, b: u8) -> &'static [u8; 256] {
    static TABLES: OnceLock<[[u8; 256]; 8]> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        let linear = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let srgb = |v: f64| {
            if v <= 0.0031308 {
                12.92 * v
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            }
        };
        std::array::from_fn(|i| {
            let ink = f64::from(expand(i as u8)) / 255.;
            let bg = 1. - ink;
            let (lo, hi) = (linear(bg), linear(ink));
            std::array::from_fn(|index| {
                let coverage = index as f64 / 255.;
                let corrected = coverage + lo * coverage * (1. - coverage);
                let out = srgb(lo + (hi - lo) * corrected);
                ((out - bg) / (ink - bg) * 255.).round() as u8
            })
        })
    });
    // Reduce each channel to the three-bit mask palette before forming
    // the neutral luminance. Red and orange can occupy different rows
    // than they would if the original unquantized RGB were used.
    fn expand(index: u8) -> u8 {
        (index << 5) | (index << 2) | (index >> 1)
    }
    let [r, g, b] = [r, g, b].map(|v| usize::from(expand(v >> 5)));
    &tables[(54 * r + 183 * g + 19 * b) >> 13]
}

fn round_rect(rect: Rect, radius: f64) -> Option<Path> {
    let Rect { x, y, w, h } = rect;
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    let bounds = sk::Rect::from_xywh(x, y, w, h)?;
    let r = (radius as f32).min(w / 2.).min(h / 2.);
    if r <= 0. {
        return Some(PathBuilder::from_rect(bounds));
    }
    let d = r * (1. - 0.5522848);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - d, y, x + w, y + d, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - d, x + w - d, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + d, y + h, x, y + h - d, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + d, x + d, y, x + r, y);
    p.close();
    p.finish()
}

// Lucide 0.468.0 paths, converted from the project's existing icons. See LUCIDE-LICENSE.
fn icons() -> &'static HashMap<String, Path> {
    static PATHS: OnceLock<HashMap<String, Path>> = OnceLock::new();
    PATHS.get_or_init(|| {
        let data: HashMap<String, String> =
            serde_json::from_str(include_str!("icons.json")).unwrap_or_default();
        data.into_iter()
            .filter_map(|(name, d)| {
                let mut p = PathBuilder::new();
                use svgtypes::SimplePathSegment::*;
                for op in svgtypes::SimplifyingPathParser::from(d.as_str()) {
                    match op.ok()? {
                        MoveTo { x, y } => p.move_to(x as f32, y as f32),
                        LineTo { x, y } => p.line_to(x as f32, y as f32),
                        CurveTo {
                            x1,
                            y1,
                            x2,
                            y2,
                            x,
                            y,
                        } => p.cubic_to(
                            x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32,
                        ),
                        Quadratic { x1, y1, x, y } => {
                            p.quad_to(x1 as f32, y1 as f32, x as f32, y as f32)
                        }
                        ClosePath => p.close(),
                    }
                }
                Some((name, p.finish()?))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translated_edge_and_layer_opacity_are_quantized_together() {
        let mut c = Canvas::new(
            Pixmap::new(12, 8).unwrap(),
            1.,
            Ink::default(),
            Feedback::default(),
        );
        let alpha = 248. / 255.;
        c.group(Rect::new(0., 0., 12., 8.), alpha, |c| {
            c.pixmap.fill(sk::Color::from_rgba8(24, 24, 30, 255));
            c.clip_band(0..48, 0.7941);
            c.clip_band(7 * 48..8 * 48, 0.2059);
        });
        assert_eq!(c.pixmap.pixel(4, 0).unwrap().red(), 19);
        assert_eq!(c.pixmap.pixel(4, 1).unwrap().red(), 23);
        assert_eq!(c.pixmap.pixel(4, 7).unwrap().red(), 5);
        assert!(c.bands.is_empty());
    }
    #[test]
    fn lab_mark_preserves_vector_fallback_while_transforming() {
        let mut c = Canvas::new(
            Pixmap::new(48, 48).unwrap(),
            1.,
            Ink::default(),
            Feedback::default(),
        );
        let r = Rect::new(3., 2., 20., 20.);
        c.set_graphic_offset_y(0.25);
        assert!(!c.lab_mark(r));
        c.set_graphic_offset_y(0.);
        c.save();
        c.scale(1.0001, 1.0001);
        assert!(!c.lab_mark(r));
        c.restore();
        assert!(c.lab_mark(r));
        let mut high = Canvas::new(
            Pixmap::new(48, 48).unwrap(),
            1.25,
            Ink::default(),
            Feedback::default(),
        );
        assert!(!high.lab_mark(r));
    }
    #[test]
    fn lcd_masks_have_independent_colour_response_and_rgb565_precision() {
        let pixel = |bg: [u8; 3], ink: [u8; 3], mask: [u8; 3]| -> [u8; 3] {
            std::array::from_fn(|k| {
                let v = ink[k];
                lcd_over(
                    bg[k],
                    v,
                    255,
                    glyph_coverage(v, v, v)[mask[k] as usize],
                    k == 1,
                    1.,
                )
            })
        };
        assert_eq!(
            pixel([28, 28, 30], [255; 3], [43, 128, 213]),
            [130, 197, 241]
        );
        assert_eq!(pixel([28, 28, 30], [255, 69, 58], [0; 3]), [28, 28, 30]);
        assert_eq!(pixel([28, 28, 30], [255, 69, 58], [255; 3]), [255, 69, 58]);
        assert_eq!(lcd_over(0, 255, 255, 248, false, 1.), 255);
        assert_eq!(lcd_over(0, 255, 255, 248, true, 1.), 251);
    }
    #[test]
    fn channel_conversion_preserves_bytes_and_truncates_before_rounding() {
        for value in 0..=255u8 {
            assert_eq!(quantize_channel(f64::from(value)), value);
        }
        assert_eq!(quantize_channel(165.504), 165);
        // At this magnitude the adjacent normalized levels map to
        // 165.499420... and 165.507202... in byte units.
        assert_eq!(quantize_channel(165.507), 165);
        assert_eq!(quantize_channel(165.508), 166);
        assert_eq!(quantize_channel(166.504), 167);
        assert_eq!(quantize_channel(-1.), 0);
        assert_eq!(quantize_channel(300.), 255);
    }

    #[test]
    fn transparent_strokes_are_composited_in_order_over_the_gradient() {
        let mut c = Canvas::new(
            Pixmap::new(272, 96).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        c.gradient(
            Rect::new(218., 22., 44., 44.),
            10.,
            145.,
            0x3b9bffff,
            0x14c4bdff,
        );
        c.icon(
            "flask-conical",
            Rect::new(228., 32., 24., 24.),
            1.75,
            0xffffffff,
        );
        let rgb = |x, y| {
            let p = c.pixmap.pixel(x, y).unwrap();
            [p.red(), p.green(), p.blue()]
        };
        assert_eq!(rgb(239, 25), [50, 165, 239]);
        assert_eq!(rgb(237, 33), [241, 249, 253]);
        assert_eq!(rgb(233, 46), [153, 216, 240]);
    }
    #[test]
    fn child_border_box_is_snapped_before_scaling_about_the_parent_origin() {
        let mut c = Canvas::new(
            Pixmap::new(160, 120).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        c.translate(0.25, 0.125);
        c.scale(0.98, 0.98);
        let rect = c.aligned_box(Rect::new(20., 30.5, 20., 20.));
        assert_eq!(rect, Rect::new(20., 31., 20., 20.));
        let mapped = c.physical(rect);
        assert_eq!(mapped.x, 0.25 + 20. * 0.98);
        assert_eq!(mapped.y, 0.125 + 31. * 0.98);
        assert_eq!(mapped.h, 20. * 0.98);
    }

    #[test]
    fn translucent_paints_round_before_coverage_and_preserve_premultiplication() {
        let red = premultiplied(255, 69, 58, 46);
        assert_eq!(red, [46, 12, 10, 46]);
        assert_eq!(covered_paint(red, 0.61), [28, 7, 6, 28]);
        let label = premultiplied(235, 235, 245, 184);
        assert_eq!(covered_paint(label, 237. / 255.), [158, 158, 165, 171]);
        for alpha in 0..=255 {
            let paint = premultiplied(255, 128, 1, alpha);
            for i in 0..=255 {
                let [r, g, b, a] = covered_paint(paint, f64::from(i) / 255.);
                assert!(r == a && g <= a && b <= a && a <= alpha);
            }
        }
    }

    #[test]
    fn scaled_digit_slot_preserves_both_partial_edges_and_single_pixel_slots() {
        let mut row = [88, 44, 22, 100].repeat(5);
        clip_glyph_row(&mut row, 1.25, 3.5);
        assert_eq!(
            row,
            [0, 0, 0, 0, 66, 33, 17, 75, 88, 44, 22, 100, 44, 22, 11, 50, 0, 0, 0, 0]
        );
        clip_glyph_row(&mut row, 2.25, 2.75);
        assert_eq!(&row[8..12], &[44, 22, 11, 50]);
        assert!(row[..8].iter().chain(&row[12..]).all(|v| *v == 0));
    }

    #[test]
    fn fractional_graphics_do_not_move_hit_boxes_or_leak_to_the_next_layer() {
        for scale in [1., 1.5, 2.] {
            let mut c = Canvas::new(
                Pixmap::new(100, 100).unwrap(),
                scale,
                Ink::default(),
                Default::default(),
            );
            let r = Rect::new(4., 8., 16., 12.);
            c.save();
            c.set_graphic_offset_y(0.25 / scale);
            c.hit(r, Action::Read);
            c.rect(r, 2., 0xffffffff);
            c.gradient(Rect { x: 26., ..r }, 2., 90., 0xff00ffff, 0x00ffffff);
            c.restore();
            assert_eq!(c.graphic_offset_y(), 0.);
            assert_eq!(c.hits[0].0, r);
            c.rect(Rect { y: 24., ..r }, 2., 0xffffffff);
            let alpha = |x: f64, y: f64| {
                c.pixmap
                    .pixel((x * scale) as u32, (y * scale) as u32)
                    .unwrap()
                    .alpha()
            };
            for x in [12., 34.] {
                assert!(alpha(x, 8.).abs_diff(191) <= 1);
                assert!(alpha(x, 20.).abs_diff(64) <= 1);
            }
            assert_eq!(alpha(12., 24.), 255);
        }
    }

    #[test]
    fn only_blank_trailing_tiles_change_the_filter_grid() {
        let mut image = Pixmap::new(10, 610).unwrap();
        for start in [0, 19, 31] {
            image.fill(sk::Color::TRANSPARENT);
            let center =
                |image: &Pixmap, h: f64| tile_center_y(image, start as f64, start as f64 + h / 2.);
            assert_eq!(center(&image, 252.), start as f64 + 126.);
            assert_eq!(center(&image, 256.), start as f64 + 128.);
            assert_eq!(center(&image, 268.), start as f64 + 128.);
            image.data_mut()[(start + 255) * 40 + 3] = 1;
            assert_eq!(center(&image, 268.), start as f64 + 134.);
            assert_eq!(center(&image, 520.), start as f64 + 256.);
            image.data_mut()[(start + 512) * 40 + 3] = 1;
            assert_eq!(center(&image, 520.), start as f64 + 260.);
        }
        assert!(!crate::blur::single_reduction(4.));
        assert!(crate::blur::single_reduction(6.));
        assert!(!crate::blur::single_reduction(10.));
    }

    #[test]
    fn filter_origin_tracks_translated_content_and_the_fixed_host_clip() {
        let panel = Rect::new(0., 0., 80., 100.);
        let center = |dy, clip| filter_center_y(panel, -24., clip, dy, 5.);
        // With no clipping the whole-number offset cancels out.
        assert_eq!(center(0., 160.), 74.);
        assert_eq!(center(4., 160.), 74.);
        assert_eq!(center(4.25, 160.), 74.5);
        assert_eq!(center(4.75, 160.), 73.5);
        // Only the top edge moves when the bottom is beyond the halo.
        assert_eq!(center(0., 85.), 62.);
        assert_eq!(center(4., 85.), 60.);
        assert_eq!(center(-2., 85.), 63.);
    }

    #[test]
    fn menu_marker_has_flat_ends_and_a_single_mitered_tip() {
        let mut c = Canvas::new(
            Pixmap::new(32, 32).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        c.menu_arrow(Rect::new(0., 0., 24., 32.), 0xffffffff);
        let a = |x, y| c.pixmap.pixel(x, y).unwrap().alpha();
        assert!(a(11, 14) > 200 && a(18, 14) > 200);
        assert_eq!(a(14, 14), 0);
        assert!(a(14, 18) > 180 && a(15, 18) > 180);
        assert_eq!(a(14, 20), 0);
        assert_eq!(a(11, 12), 0);
    }

    #[test]
    fn css_border_keeps_its_outer_edge_and_hollow_center() {
        let mut c = Canvas::new(
            Pixmap::new(64, 32).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        for width in [20., 40.] {
            c.pixmap.fill(sk::Color::TRANSPARENT);
            c.border(Rect::new(5., 5., width, 20.), 10., 0xffffffff, 1.);
            let alpha = |x, y| c.pixmap.pixel(x, y).unwrap().alpha();
            assert_eq!(alpha(15, 4), 0);
            assert!(alpha(15, 5) > 240);
            assert_eq!(alpha(15, 15), 0);
            assert_eq!(alpha(5, 5), 0);
        }
    }

    #[test]
    fn fractional_host_clip_excludes_the_transparent_column_after_filtering() {
        let mut c = Canvas::new(
            Pixmap::new(40, 32).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        c.position_host(3.75, 0., 0.);
        let bounds = Rect::new(0., 0., 31.8, 30.);
        let path = round_rect(bounds, 6.).unwrap();
        c.clip_host(&path, bounds);
        c.layer(
            Layer {
                opacity: 0.85,
                blur: 1.5,
                ..Layer::default()
            },
            bounds,
            LayerContent::Single,
            |c| c.rect(bounds, 0., 0xffffffff),
        );
        assert_eq!(c.pixmap.pixel(3, 15).unwrap().alpha(), 0);
        assert!(c.pixmap.pixel(4, 15).unwrap().alpha() > 0);
        assert_eq!(c.pixmap.pixel(4, 0).unwrap().alpha(), 0);
        assert_eq!(c.pixmap.pixel(36, 15).unwrap().alpha(), 0);
    }
    #[test]
    fn a_translated_host_keeps_partial_coverage_only_inside_its_contour() {
        for shift in [-0.25, 0.25] {
            let mut c = Canvas::new(
                Pixmap::new(48, 36).unwrap(),
                1.,
                Ink::default(),
                Default::default(),
            );
            c.position_host(6. + shift, 0., shift);
            let bounds = Rect::new(0., 0., 32., 32.);
            c.clip_host(&round_rect(bounds, 6.).unwrap(), bounds);
            c.rect(Rect::new(-3., 0., 40., 32.), 0., 0xffffffff);
            let alpha = |x| c.pixmap.pixel(x, 16).unwrap().alpha();
            let (a, b) = if shift > 0. { (6, 38) } else { (5, 37) };
            assert_eq!(alpha(a - 1), 0);
            assert_eq!(alpha(b + 1), 0);
            assert_eq!(alpha(19), 255);
            assert!((1..255).contains(&alpha(a)));
            assert!((1..255).contains(&alpha(b)));
            assert_eq!(u16::from(alpha(a)) + u16::from(alpha(b)), 255);
        }
    }
    #[test]
    fn host_motion_survives_control_snapping_on_both_sides_of_a_pixel() {
        for dpi in [1., 1.25, 2.] {
            for shift in [-2.5, -0.25, 0., 0.25, 2.5] {
                let mut c = Canvas::new(
                    Pixmap::new(140, 80).unwrap(),
                    dpi,
                    Ink::default(),
                    Default::default(),
                );
                c.position_host(13.25 + shift, 0., shift);
                let r = c.aligned_box(Rect::new(4.1, 0., 24., 24.));
                let expected = (17.35 * dpi).round() + shift * dpi;
                assert!((c.physical(r).x - expected).abs() < 1e-10);
                assert_eq!(c.can_place_bitmap(), (shift * dpi).fract() == 0.);
                c.hit(r, Action::Collapse);
                assert!((c.hits[0].0.x * dpi - expected).abs() < 1e-10);
            }
        }
    }
    #[test]
    fn scroll_layer_snaps_only_its_origin() {
        let mut c = Canvas::new(
            Pixmap::new(460, 280).unwrap(),
            1.25,
            Ink::default(),
            Default::default(),
        );
        c.translate(0.27, 0.51);
        c.scale(0.962, 0.962);
        let view = Rect::new(16., 60., 322., 104.);
        let p = c.physical(view);
        c.save();
        c.clip(view);
        c.snap_origin(view);
        let snapped = c.physical(view);
        assert_eq!((snapped.x, snapped.y), (p.x.round(), p.y.round()));
        assert_eq!((snapped.w, snapped.h), (p.w, p.h));
        assert_eq!((c.t.clip.x, c.t.clip.y), (p.x, p.y));
        c.translate(0., -3.125);
        assert!((c.physical(view).y - snapped.y + 3.125 * 1.25 * 0.962).abs() < 1e-10);
        c.restore();
        assert_eq!(c.physical(view).y, p.y);
    }
    #[test]
    fn card_corners_follow_device_coverage_and_preserve_a_flat_interior() {
        let mut c = Canvas::new(
            Pixmap::new(72, 56).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        c.rect(Rect::new(0., 0., 72., 56.), 12., 0x1c1c1eff);
        for (x, red) in [
            (0, 0),
            (7, 4),
            (8, 13),
            (9, 20),
            (10, 25),
            (11, 28),
            (24, 28),
        ] {
            assert_eq!(c.pixmap.pixel(x, 0).unwrap().red(), red);
            assert_eq!(c.pixmap.pixel(71 - x, 55).unwrap().red(), red);
        }
        assert_eq!(c.pixmap.pixel(36, 28).unwrap().alpha(), 255);
    }
    #[test]
    fn moving_slot_snaps_translation_independently_of_fractional_layout() {
        let c = Canvas::new(
            Pixmap::new(85, 90).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        let r = Rect::new(0., 42.953125, 18.875, 40.109375);
        let y = c.snap(r).y + c.snap_delta_y(16.5262);
        assert_eq!((y, y - c.snap_delta_y(r.h)), (60., 20.));
    }
    #[test]
    fn graphics_keep_the_same_hit_target_at_fractional_layer_offsets() {
        for dpi in [1., 1.25, 1.5, 2.] {
            let mut c = Canvas::new(
                Pixmap::new(320, 120).unwrap(),
                dpi,
                Ink::default(),
                Default::default(),
            );
            c.translate(18.125, 5.8125);
            c.scale(0.984, 0.984);
            let r = Rect::new(4., 8., 96., 24.);
            c.hit(r, Action::Expand);
            c.graphic_group(r, 0.61, |layer| {
                layer.hit(r, Action::Expand);
                layer.rect(r, 8., 0xffdd88ff);
            });
            c.hit(r, Action::Expand);
            let a = c.hits[0].0;
            for (b, _) in &c.hits[1..] {
                assert!((b.x - a.x).abs() < 1e-9 && (b.y - a.y).abs() < 1e-9);
                assert!((b.w - a.w).abs() < 1e-9 && (b.h - a.h).abs() < 1e-9);
            }
            assert!(c.pixmap.pixels().iter().any(|p| p.alpha() == 156));
        }
    }

    #[test]
    fn a_scaled_viewport_clips_each_edge_once_including_a_single_column() {
        let mut c = Canvas::new(
            Pixmap::new(8, 8).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        c.translate(1.25, 2.25);
        c.scale(0.5, 0.5);
        c.clip_scroller(Rect::new(0., 0., 7., 5.));
        let mask = c.t.mask.as_ref().unwrap().data();
        assert_eq!(mask[2 * 8 + 1], quantize_channel(255. * 0.75 * 0.75));
        assert_eq!(mask[3 * 8 + 1], quantize_channel(255. * 0.75));
        assert_eq!(mask[3 * 8 + 2], 255);
        assert_eq!(mask[4 * 8 + 4], quantize_channel(255. * 0.75 * 0.75));
        assert_eq!(mask[4 * 8 + 5], 0);
        c.clip_scroller(Rect::new(0., 0., 1., 5.));
        let mask = c.t.mask.as_ref().unwrap().data();
        assert_eq!(mask[3 * 8 + 1], quantize_channel(191. * 0.5));
        assert_eq!(mask[3 * 8 + 2], 0);
    }

    #[test]
    fn grouped_hits_keep_desktop_origin_under_dpi_and_clipping() {
        let mut c = Canvas::new(
            Pixmap::new(600, 300).unwrap(),
            1.5,
            Ink::default(),
            Default::default(),
        );
        c.translate(100., 10.);
        c.clip(Rect::new(0., 0., 100., 100.));
        c.group(Rect::new(10., 20., 100., 60.), 0., |c| {
            c.group(Rect::new(30., 32., 90., 32.), 0.5, |c| {
                c.hit(Rect::new(30., 32., 90., 32.), Action::Expand);
            });
        });
        let (box_, _) = &c.hits[0];
        assert!(box_.contains(130., 42.) && !box_.contains(201., 42.));
    }
    #[test]
    fn gradient_phase_survives_offscreen_groups() {
        let new = || {
            Canvas::new(
                Pixmap::new(110, 71).unwrap(),
                1.,
                Ink::default(),
                Default::default(),
            )
        };
        let mut direct = new();
        let mut layered = new();
        let r = Rect::new(21., 9., 44., 44.);
        let paint = |c: &mut Canvas| c.gradient(r, 10., 145., 0x3b9bffff, 0x14c4bdff);
        paint(&mut direct);
        layered.layer(Layer::default(), r, LayerContent::Single, paint);
        assert_eq!(direct.pixmap.data(), layered.pixmap.data());
        for x in 0..8 {
            for y in 0..8 {
                let d = gradient_dither(x, y);
                assert!(d.abs() < 0.5);
                assert_eq!(d, gradient_dither(x + 8, y - 8));
            }
        }
    }
    #[test]
    fn text_fade_applies_a_single_byte_opacity_to_the_rasterized_glyph() {
        let _session = typeface::initialize().unwrap();
        let render = |opacity| {
            let mut c = Canvas::new(
                Pixmap::new(54, 64).unwrap(),
                1.,
                Ink::default(),
                Default::default(),
            );
            c.alpha(opacity);
            c.text(
                "8",
                Rect::new(0., 0., 54., 64.),
                34.,
                600,
                0xffffffff,
                Align::Center,
            );
            c.pixmap
        };
        let full = render(1.);
        assert!(full.data().iter().any(|v| (1..255).contains(v)));
        for opacity in [0., 0.3, 0.514667, 0.850667, 1.] {
            let level = (opacity * 255.0_f64).round() / 255.;
            let faded = render(opacity);
            for (&a, &b) in full.data().iter().zip(faded.data()) {
                assert_eq!(b, quantize_channel(f64::from(a) * level));
            }
        }
    }
    #[test]
    fn clipped_glyphs_and_subpixel_coverage_are_premultiplied() {
        let _session = typeface::initialize().unwrap();
        let mut c = Canvas::new(
            Pixmap::new(170, 40).unwrap(),
            1.,
            Ink::default(),
            Default::default(),
        );
        c.clip_text(Rect::new(4., 2., 69., 27.));
        c.lcd();
        c.text(
            "测试 09:59",
            Rect::new(0., 0., 162., 34.),
            23.,
            600,
            0xebebf599,
            Align::Left,
        );
        let mut touched = false;
        for (i, p) in c.pixmap.pixels().iter().enumerate() {
            assert!(p.red().max(p.green()).max(p.blue()) <= p.alpha());
            if p.alpha() > 0 {
                assert!((4..73).contains(&(i % 170)) && (2..29).contains(&(i / 170)));
                touched = true;
            }
        }
        assert!(touched);
    }
    #[test]
    fn lucide_paths_all_parse() {
        let data: serde_json::Value = serde_json::from_str(include_str!("icons.json")).unwrap();
        for name in data.as_object().unwrap().keys() {
            assert!(super::icons().contains_key(name), "{name}");
        }
    }
}
