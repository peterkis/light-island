//! Anchor consecutive animation wakes to the requested display period.
//! A delayed frame still uses real elapsed time. No frame is queued after rest.
#[derive(Default)]
pub(super) struct Cadence {
    target: Option<(f64, f64)>,
}

impl Cadence {
    pub(super) fn schedule(
        &mut self,
        now: f64,
        period: f64,
        motion: bool,
        next_ms: Option<f64>,
    ) -> f64 {
        let last = self.target.take();
        let delay = next_ms
            .filter(|t| t.is_finite())
            .unwrap_or(f64::INFINITY)
            .max(0.);
        if !motion || delay != period {
            // A source, timer or input deadline owns this wake.
            return now + delay;
        }
        // Correct only normal one-shot timer oversleep. An earlier input, a
        // refresh-rate change or a long stall establishes a fresh sequence
        // so there is no burst of catch-up paints.
        let base = match last {
            Some((due, old)) if old == period && (0.0..=period * 0.25).contains(&(now - due)) => {
                due
            }
            _ => now,
        };
        let target = base + period;
        self.target = Some((target, period));
        target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_wake_errors_do_not_add_a_frame_to_a_long_reveal() {
        for hz in [24., 60., 120., 144., 240., 480.] {
            let frame = 1000. / hz;
            let mut clock = Cadence::default();
            let mut now = 0.;
            for n in 1..=180 {
                let end = clock.schedule(now, frame, true, Some(frame));
                assert!((end - f64::from(n) * frame).abs() < 1e-8);
                now = end + 0.4;
            }
        }
    }

    #[test]
    fn deadlines_interrupt_without_creating_a_periodic_timer() {
        let mut clock = Cadence::default();
        assert_eq!(clock.schedule(0., 16., true, Some(16.)), 16.);
        assert_eq!(clock.schedule(16.5, 16., true, Some(2.)), 18.5);
        assert_eq!(clock.schedule(18.5, 16., true, Some(16.)), 34.5);
        assert_eq!(clock.schedule(35., 16., false, Some(16.)), 51.);
        assert_eq!(clock.schedule(51., 16., false, None), f64::INFINITY);
        assert_eq!(clock.schedule(150., 16., false, Some(-1.)), 150.);
        assert_eq!(
            clock.schedule(180., 16., false, Some(f64::NAN)),
            f64::INFINITY
        );
    }

    #[test]
    fn stale_targets_and_early_input_never_compress_a_new_motion() {
        let mut clock = Cadence::default();
        assert_eq!(clock.schedule(0., 16., true, Some(16.)), 16.);
        assert_eq!(clock.schedule(100., 16., true, Some(16.)), 116.);
        assert_eq!(clock.schedule(101., 16., true, Some(16.)), 117.);
        assert_eq!(clock.schedule(117.5, 8., true, Some(8.)), 125.5);
        assert_eq!(clock.schedule(126., 8., true, Some(8.)), 133.5);
    }
}
