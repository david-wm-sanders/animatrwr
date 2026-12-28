//! Viewer overlay and modal picker. The HUD observes the completed animation update.
mod hud;
mod search;
mod tools;

use bevy::{camera::RenderTarget, prelude::*, window::PrimaryWindow};

/// Read the image directly so the first Update can lay out the HUD before
/// Bevy computes the camera viewport in `PostUpdate`.
#[derive(bevy::ecs::system::SystemParam)]
struct ViewerViewport<'w, 's> {
    window: Option<Single<'w, 's, &'static Window, With<PrimaryWindow>>>,
    target: Option<Single<'w, 's, &'static RenderTarget, With<super::camera::ViewerCamera>>>,
    images: Option<Res<'w, Assets<Image>>>,
}

impl ViewerViewport<'_, '_> {
    fn size(&self) -> Option<Vec2> {
        if let Some(window) = &self.window {
            return Some(window.size());
        }
        let RenderTarget::Image(target) = **self.target.as_ref()? else {
            return None;
        };
        let image = self.images.as_ref()?.get(&target.handle)?;
        Some(image.size().as_vec2() / target.scale_factor)
    }
}

#[cfg(test)]
pub(super) use hud::FrameStats;
pub(super) use hud::Status;
pub(super) use search::SearchState;
pub(super) use tools::ToolPanel;

pub(super) fn register(app: &mut App) {
    let feedback = app
        .world()
        .get_resource::<super::settings::ViewerPreferences>()
        .map_or_else(Default::default, |prefs| prefs.feedback);
    app.insert_resource(feedback);
    app.init_resource::<SearchState>();
    hud::register(app);
    search::register(app);
    if app.is_plugin_added::<bevy::ui::UiPlugin>() {
        tools::register(app);
    }
}
