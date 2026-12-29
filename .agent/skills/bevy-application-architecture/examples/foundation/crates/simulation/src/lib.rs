//! Rotation rules shared by a host and plain Rust tests.

use std::time::Duration;

/// Whole degrees per second. Keep the same bounds for files and widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Speed(u16);

impl Speed {
    pub const MIN: u16 = 0;
    pub const MAX: u16 = 360;

    pub fn new(degrees: f64) -> Option<Self> {
        let range = f64::from(Self::MIN)..=f64::from(Self::MAX);
        if range.contains(&degrees) && degrees.fract() == 0.0 {
            Some(Self(degrees as u16))
        } else {
            None
        }
    }

    pub fn degrees(self) -> u16 {
        self.0
    }

    pub fn radians(self, elapsed: Duration, paused: bool) -> f32 {
        if paused {
            0.0
        } else {
            f32::from(self.0).to_radians() * elapsed.as_secs_f32()
        }
    }
}

/// Preview a rate without changing the committed rate or rewinding the angle.
pub struct SpeedPreview {
    default: Speed,
    committed: Speed,
    draft: Option<Speed>,
}

impl SpeedPreview {
    pub fn new(default: Speed, initial: Option<Speed>) -> Self {
        Self {
            default,
            committed: initial.unwrap_or(default),
            draft: None,
        }
    }

    pub fn live(&self) -> Speed {
        self.draft.unwrap_or(self.committed)
    }

    pub fn preview(&mut self, speed: Speed) {
        self.draft = Some(speed);
    }

    pub fn reset(&mut self) {
        self.draft = Some(self.default);
    }

    pub fn cancel(&mut self) {
        self.draft = None;
    }

    /// Publish only when the consumer accepts the override or removal.
    pub fn apply<E>(&mut self, save: impl FnOnce(Option<Speed>) -> Result<(), E>) -> Result<(), E> {
        if let Some(next) = self.draft {
            save((next != self.default).then_some(next))?;
            self.committed = next;
            self.draft = None;
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct Simulation {
    paused: bool,
}

impl Simulation {
    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    pub fn paused(&self) -> bool {
        self.paused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_rejects_invalid_input_before_conversion() {
        for value in [
            -1.0,
            361.0,
            42.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(Speed::new(value), None);
        }
        assert_eq!(Speed::new(0.0).unwrap().degrees(), 0);
        assert_eq!(Speed::new(360.0).unwrap().degrees(), 360);
    }

    #[test]
    fn rotation_uses_elapsed_time_only_while_running() {
        let speed = Speed::new(180.0).unwrap();
        let half = Duration::from_millis(500);
        assert_eq!(speed.radians(half, false), std::f32::consts::FRAC_PI_2);
        assert_eq!(speed.radians(half, true), 0.0);
        assert_eq!(speed.radians(Duration::ZERO, false), 0.0);
    }

    #[test]
    fn reset_previews_the_default_until_accepted() {
        let default = Speed::new(60.0).unwrap();
        let saved = Speed::new(90.0).unwrap();
        let mut rate = SpeedPreview::new(default, Some(saved));
        rate.reset();
        assert_eq!(rate.live(), default);
        rate.cancel();
        assert_eq!(rate.live(), saved);
        rate.reset();
        let result = rate.apply(|next| {
            assert_eq!(next, None);
            Ok::<_, ()>(())
        });
        assert_eq!(result, Ok(()));
        assert_eq!(rate.live(), default);
        assert_eq!(rate.draft, None);
    }

    #[test]
    fn starts_running_and_toggles_both_ways() {
        let mut simulation = Simulation::default();
        assert!(!simulation.paused());
        simulation.toggle_pause();
        assert!(simulation.paused());
        simulation.toggle_pause();
        assert!(!simulation.paused());
    }
}
