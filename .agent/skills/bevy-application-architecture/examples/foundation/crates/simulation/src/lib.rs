//! Pause state shared by a host and plain Rust tests.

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
    fn starts_running_and_toggles_both_ways() {
        let mut simulation = Simulation::default();
        assert!(!simulation.paused());
        simulation.toggle_pause();
        assert!(simulation.paused());
        simulation.toggle_pause();
        assert!(!simulation.paused());
    }
}
