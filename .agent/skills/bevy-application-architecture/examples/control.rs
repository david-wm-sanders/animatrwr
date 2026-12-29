//! Pure decision checks. The host supplies edges after focus dispatch.

#[derive(Clone, Copy, Default)]
struct Input {
    space_pressed: bool,
    pause_activated: bool,
    widget_owns_space: bool,
    blocked_at_collection: bool,
}

fn pause_requested(input: Input, blocked_at_use: bool) -> bool {
    !input.blocked_at_collection
        && !blocked_at_use
        && (input.pause_activated || (input.space_pressed && !input.widget_owns_space))
}

#[derive(Default)]
struct Simulation {
    paused: bool,
}

impl Simulation {
    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }
}

fn button_key(simulation: &Simulation) -> &'static str {
    if simulation.paused {
        "playback-resume"
    } else {
        "playback-pause"
    }
}

#[test]
fn one_toggle() {
    for (space_pressed, pause_activated) in [(true, false), (false, true), (true, true)] {
        let mut simulation = Simulation::default();
        let input = Input {
            space_pressed,
            pause_activated,
            ..Input::default()
        };
        if pause_requested(input, false) {
            simulation.toggle_pause();
        }
        assert!(simulation.paused);
        assert!(!pause_requested(Input::default(), false));
    }
}

#[test]
fn focused_space() {
    let mut input = Input {
        space_pressed: true,
        widget_owns_space: true,
        ..Input::default()
    };
    assert!(!pause_requested(input, false));
    input.pause_activated = true;
    assert!(pause_requested(input, false));
}

#[test]
fn modal_boundary() {
    for (collected, current) in [(true, false), (false, true), (true, true)] {
        let input = Input {
            pause_activated: true,
            blocked_at_collection: collected,
            ..Input::default()
        };
        assert!(!pause_requested(input, current));
    }
}

#[test]
fn button_offers_next_action() {
    let mut simulation = Simulation::default();
    assert_eq!(button_key(&simulation), "playback-pause");
    simulation.toggle_pause();
    assert_eq!(button_key(&simulation), "playback-resume");
}

// Illustrative bounds in degrees per second. Cancel discards the draft.
fn preview(saved: u16, draft: Option<u16>) -> Option<u16> {
    let speed = draft.unwrap_or(saved);
    (speed <= 360).then_some(speed)
}

#[test]
fn preview_is_reversible() {
    let saved = 60;
    assert_eq!(preview(saved, Some(90)), Some(90));
    assert_eq!(preview(saved, Some(400)), None);
    assert_eq!(preview(saved, None), Some(60));
}
