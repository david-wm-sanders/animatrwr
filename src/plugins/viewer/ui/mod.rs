//! Viewer overlay and modal picker. The HUD observes the completed animation update.
mod hud;
mod search;

use bevy::prelude::*;

pub(super) use search::SearchState;

pub(super) fn register(app: &mut App) {
    app.init_resource::<SearchState>();
    hud::register(app);
    search::register(app);
}
