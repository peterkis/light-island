use super::{bridge, Rect, Tether, Unit, Visual};
use crate::{
    content,
    draw::Canvas,
    lighting::Light,
    motion::Frame,
    state::State,
    window::{self, Companion, Env},
};

fn fill(c: &mut Canvas, points: &[[f64; 2]]) {
    let mut path = tiny_skia::PathBuilder::new();
    path.move_to(points[0][0] as f32, points[0][1] as f32);
    for &[x, y] in &points[1..] {
        path.line_to(x as f32, y as f32);
    }
    path.close();
    if let Some(path) = path.finish() {
        c.path(&path, 0x000000ff);
    }
}

/// A separate target has just one convex black body. Keep the fully opaque
/// interior for GPUI and the subpixel boundary in the premultiplied layer.
fn lift_body(pixmap: &mut tiny_skia::Pixmap) -> Vec<[u16; 2]> {
    let stride = pixmap.width() as usize * 4;
    pixmap
        .data_mut()
        .chunks_exact_mut(stride)
        .map(|row| {
            let (pixels, _) = row.as_chunks_mut::<4>();
            let Some(left) = pixels.iter().position(|p| p[3] == 255) else {
                return [0, 0];
            };
            let count = pixels[left..].iter().take_while(|p| p[3] == 255).count();
            let right = left + count;
            pixels[left..right].fill([0; 4]);
            [left as u16, right as u16]
        })
        .collect()
}

impl Visual {
    fn ink(self, c: &mut Canvas, s: &State, f: &Frame, r: Rect) {
        let action = self.unit.action();
        let hovered = c.ink.hover.as_ref() == Some(&action);
        let focused = c.ink.keyboard && c.ink.focus.as_ref() == Some(&action);
        let background = if self.pressed { 0xffffff36 } else { 0xffffff1e };
        if hovered || self.pressed || focused {
            let inner = Rect::new(r.x + 4., r.y + 4., r.w - 8., r.h - 8.);
            c.rect(
                inner,
                inner.h * 0.5,
                if focused { 0x498be873 } else { background },
            );
        }
        content::pill(c, s, f, r, self.unit == Unit::Clock);
    }
}

impl Tether {
    /// Draw in the original client coordinate system while a bridge could
    /// form. Far from the dock only the small capsule needs a separate target.
    pub(crate) fn render(
        &mut self,
        v: Visual,
        c: &mut Canvas,
        state: &State,
        env: &Env,
        frame: &Frame,
        output: &mut window::Frame,
    ) -> bool {
        let dock = self.dock.expect("a compact frame owns the dock");
        output.separate = v.moving;
        if let Some(r) = self.hit {
            c.hits.push((r, v.unit.action()));
        }
        let r = v.bounds;
        let dpi = env.scale;
        if v.moving {
            let amount = ((bridge::gap(dock, r) + 10.) / 20.).clamp(0., 1.);
            if amount > 0. {
                output.pill_shadow = Some(window::Shadow {
                    settled: !v.active,
                    width: r.w,
                    height: r.h,
                    radius: r.h / 2.,
                    shift: super::centre(r).0,
                    top: r.y,
                    alpha: amount * (0.66 + 0.25 * self.lift.x),
                });
            }
        }
        if v.outside {
            // Fixed local backing size during pickup/putdown. Quantize only
            // the window origin and carry the remainder into the vector path.
            let Some(spec) = self.spec else { return false };
            let w = (spec.size.0 * 1.04 * dpi).ceil() as u32 + 8;
            let h = (spec.size.1 * 1.04 * dpi).ceil() as u32 + 8;
            let x = (super::centre(r).0 * dpi - w as f64 * 0.5).round() as i32;
            let y = (super::centre(r).1 * dpi - h as f64 * 0.5).round() as i32;
            let local = Rect::new(r.x - x as f64 / dpi, r.y - y as f64 / dpi, r.w, r.h);
            let Some(pixmap) = tiny_skia::Pixmap::new(w, h) else {
                return false;
            };
            let mut canvas = Canvas::new(
                pixmap,
                dpi,
                c.ink.clone(),
                std::mem::take(&mut self.feedback),
            );
            let points = bridge::capsule(local);
            fill(&mut canvas, &points);
            let shell = if env.gpu {
                lift_body(&mut canvas.pixmap)
            } else {
                Vec::new()
            };
            v.ink(&mut canvas, state, frame, local);
            self.feedback = canvas.feedback;
            let mut target = window::Frame {
                pixmap: Some(canvas.pixmap),
                polygons: vec![points],
                shell,
                light: (env.liquid && !frame.reduced).then(|| Light::new(h, state.hovered)),
                epoch: state.epoch,
                ..Default::default()
            };
            if !env.gpu {
                target.finish_cpu();
            }
            output.companion = Some(Box::new(Companion {
                origin: (x, y),
                frame: target,
            }));
        } else {
            c.save();
            c.translate(-dock.x, -dock.y);
            if v.moving {
                for path in bridge::contours(dock, r, v.bridge) {
                    fill(c, &path);
                    output.polygons.push(path);
                }
            }
            std::mem::swap(&mut c.feedback, &mut self.feedback);
            c.group(r, v.opacity, |c| {
                if v.moving {
                    let capsule = bridge::capsule(r);
                    fill(c, &capsule);
                    output.polygons.push(capsule);
                }
                v.ink(c, state, frame, r);
            });
            std::mem::swap(&mut c.feedback, &mut self.feedback);
            c.restore();
        }
        v.active || self.feedback.active
    }
}
