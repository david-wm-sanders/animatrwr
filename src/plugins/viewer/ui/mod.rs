//! Viewer overlay and modal picker. The HUD observes the completed animation update.
mod hud;
mod search;
mod tools;

use bevy::prelude::*;

#[cfg(test)]
pub(super) use hud::FrameStats;
pub(super) use hud::Status;
pub(super) use search::SearchState;
pub(super) use tools::ToolPanel;

pub(super) fn register(app: &mut App) {
    app.init_resource::<SearchState>();
    hud::register(app);
    search::register(app);
    if app.is_plugin_added::<bevy::ui::UiPlugin>() {
        tools::register(app);
    }
}
