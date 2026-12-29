//! Time is monotonic milliseconds at the boundary, seconds in the spring.
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Spring {
    pub x: f64,
    pub v: f64,
    pub target: f64,
}

impl Spring {
    pub fn new(x: f64) -> Self {
        Self {
            x,
            v: 0.,
            target: x,
        }
    }

    pub fn finish(&mut self) {
        self.x = self.target;
        self.v = 0.;
    }

    pub fn press(&mut self, elapsed_ms: f64) -> bool {
        self.step(400., 24., elapsed_ms)
    }

    /// Semi-implicit Euler. Keep the exact order of operations of the reference spring,
    /// including ceil at frame boundaries and the per-axis rest test.
    pub fn step(&mut self, k: f64, c: f64, elapsed_ms: f64) -> bool {
        let dt = (elapsed_ms / 1000.).clamp(0., 1. / 30.);
        let n = (dt / (1. / 240.)).ceil().max(1.) as u8;
        let h = dt / f64::from(n);
        for _ in 0..n {
            self.v += (-k * (self.x - self.target) - c * self.v) * h;
            self.x += self.v * h;
        }
        let quiet = self.v.abs() < 0.01 && (self.x - self.target).abs() < 0.05;
        if quiet {
            self.finish();
        }
        quiet
    }
}

fn cubic(t: f64, a: f64, b: f64) -> f64 {
    let s = 1. - t;
    t * (3. * s * (s * a + t * b) + t * t)
}

/// CSS and WAAPI invert x on the authored cubic before evaluating y.
pub(crate) fn cubic_bezier(progress: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    if !(0.0..1.).contains(&progress) || progress == 0. {
        return progress.clamp(0., 1.);
    }
    let (mut low, mut high) = (0., 1.);
    for _ in 0..30 {
        let t = (low + high) * 0.5;
        if cubic(t, x1, x2) < progress {
            low = t;
        } else {
            high = t;
        }
    }
    cubic((low + high) * 0.5, y1, y2)
}

// The original content timeline has a subtly different interpolation from CSS.
// These subdivisions (in 1/64 of cubic parameter t) and uniform x intervals were
// measured from the two CustomEase curves in the reference animation. Compute the table
// once, using only the authored curves. No JS, animation frames or images ship.
fn samples<const N: usize>(curve: [f64; 4], spans: &[(usize, usize)]) -> [f64; N] {
    let [x1, y1, x2, y2] = curve;
    let mut table = [0.; N];
    let mut prev = 0;
    let mut i = 0;
    let (mut x0, mut y0) = (0., 0.);
    for &(end, step) in spans {
        for j in (prev + step..=end).step_by(step) {
            let t = j as f64 / 64.;
            let (x, y) = (cubic(t, x1, x2), cubic(t, y1, y2));
            while i < N {
                let time = i as f64 / (N - 1) as f64;
                if time > x {
                    break;
                }
                table[i] = y0 + (y - y0) * ((time - x0) / (x - x0));
                i += 1;
            }
            x0 = x;
            y0 = y;
        }
        prev = end;
    }
    table
}

fn interpolate(t: f64, samples: &[f64]) -> f64 {
    let x = t.clamp(0., 1.) * (samples.len() - 1) as f64;
    let i = (x as usize).min(samples.len() - 2);
    samples[i] + (x - i as f64) * (samples[i + 1] - samples[i])
}

pub(super) fn enter(t: f64, lab: bool) -> f64 {
    static OUT: LazyLock<[f64; 124]> =
        LazyLock::new(|| samples([0.2, 0.8, 0.2, 1.], &[(8, 4), (20, 2), (56, 1), (64, 2)]));
    if lab {
        1. - (1. - t.clamp(0., 1.)).powi(3)
    } else {
        interpolate(t, &*OUT)
    }
}

pub(super) fn exit(t: f64, lab: bool) -> f64 {
    static IN: LazyLock<[f64; 54]> =
        LazyLock::new(|| samples([0.4, 0., 1., 1.], &[(20, 1), (48, 2), (64, 8)]));
    if lab {
        t.clamp(0., 1.).powi(3)
    } else {
        interpolate(t, &*IN)
    }
}
