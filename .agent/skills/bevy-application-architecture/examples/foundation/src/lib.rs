//! # Pause contract
//!
//! Install [`PausePlugin`] once after the host's basic plugins. No window,
//! assets or renderer are required. The plugin owns [`Playback`] and registers
//! [`TogglePause`]. The host owns focus and sends accepted press edges.
//!
//! Write before [`PauseSet::Apply`] in [`Update`]. Multiple requests in the
//! same update count as one toggle. Observe the resulting state after that
//! set. Readers that skipped a frame can always query the current state.
//!
//! ```
//! use bevy::prelude::*;
//! use pause_host::{PausePlugin, Playback, TogglePause};
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, PausePlugin));
//! app.world_mut().write_message(TogglePause);
//! app.update();
//! assert!(app.world().resource::<Playback>().paused());
//! ```

use bevy::prelude::*;
use simulation::Simulation;

/// Registers the single writer of playback state.
pub struct PausePlugin;

/// Read the current simulation state through this resource.
#[derive(Resource, Default)]
pub struct Playback(Simulation);

impl Playback {
    pub fn paused(&self) -> bool {
        self.0.paused()
    }
}

/// One accepted button or shortcut press.
#[derive(Message)]
pub struct TogglePause;

/// Ordering boundary for host producers and consumers in `Update`.
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub enum PauseSet {
    Apply,
}

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Playback>()
            .add_message::<TogglePause>()
            .add_systems(Update, apply.in_set(PauseSet::Apply));
    }
}

fn apply(mut requests: MessageReader<TogglePause>, mut playback: ResMut<Playback>) {
    if requests.read().count() > 0 {
        playback.0.toggle_pause();
    }
}
