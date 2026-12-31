//! Stress-test transitions own the grid entities, leaving the single-model selection intact.
use super::{
    ViewerMode,
    catalog::{CatalogSelection, ViewerSelection, preferred_clip},
};
use bevy::prelude::*;
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::{
    PoseEvaluationPolicy, VoxelAnimSet, components::AnimationPlayer,
    spawn_voxel_character_with_playback,
};
use rwr_catalog::integration::LoadedCatalog;

/// Requests one transition between the single viewer and LAB BENCH.
/// Multiple requests in the same update coalesce.
#[derive(Message)]
pub struct ToggleGrid;

pub(super) struct StressTestPlugin;

impl Plugin for StressTestPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ToggleGrid>()
            .init_resource::<StressTestState>()
            .add_systems(Update, toggle.in_set(super::ViewerSet::Mode))
            .add_systems(
                Update,
                grid_pose_policy
                    .after(VoxelAnimSet::Spawn)
                    .before(VoxelAnimSet::Animate),
            );
    }
}

#[derive(Resource, Default)]
pub(super) struct StressTestState {
    characters: Vec<Entity>,
    clip_name: String,
}

#[derive(Component)]
pub(super) struct StressTestCharacter;

// Stick overlays consume joints directly. Single-view characters also keep
// the default policy for camera fitting and frozen F12 captures.
fn grid_pose_policy(
    viewer: Res<super::AnimationViewer>,
    mut grid: Query<&mut PoseEvaluationPolicy, With<StressTestCharacter>>,
) {
    let policy = if viewer.show_sticks {
        PoseEvaluationPolicy::Always
    } else {
        PoseEvaluationPolicy::WhenVisible
    };
    for mut current in &mut grid {
        current.set_if_neq(policy);
    }
}

/// A square footprint with a possibly incomplete last row.
pub(super) struct Grid {
    columns: usize,
    rows: usize,
}

impl Grid {
    pub(super) const SPACING: f32 = 65.0;

    pub(super) fn new(count: usize) -> Self {
        let columns = count.saturating_sub(1).isqrt() + 1;
        Self {
            columns,
            rows: count.div_ceil(columns),
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "Grid coordinates use Bevy world-space floats, indexing remains integral"
    )]
    fn position(&self, index: usize) -> Vec3 {
        let centered = |i: usize, n: usize| (i as f32 - (n as f32 - 1.0) * 0.5) * Self::SPACING;
        Vec3::new(
            centered(index % self.columns, self.columns),
            0.0,
            centered(index / self.columns, self.rows),
        )
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "Grid coordinates use Bevy world-space floats, indexing remains integral"
    )]
    pub(super) fn camera_distance(&self) -> f32 {
        (self.columns.max(self.rows) as f32 * Self::SPACING * 0.5 * 3.5).max(180.0)
    }
}

fn toggle(
    mut requests: MessageReader<ToggleGrid>,
    search: Res<super::ui::SearchState>,
    mut mode: ResMut<ViewerMode>,
    mut state: ResMut<StressTestState>,
    data: CatalogSelection,
    mut commands: Commands,
    players: Query<&AnimationPlayer>,
) {
    if requests.read().count() == 0 || search.open {
        return;
    }
    let CatalogSelection {
        catalog,
        mut selection,
        animations,
    } = data;
    let Some(handle) = &catalog.animations else {
        warn!("Stress test requires the external RWR model catalog");
        return;
    };
    let Some(animation) = animations.get(handle) else {
        warn!("Stress test animations are not ready");
        return;
    };
    if catalog.models.is_empty() {
        warn!("Stress test has no loaded RWR models");
        return;
    }

    match *mode {
        ViewerMode::SingleModel => {
            let playback = selection
                .character
                .and_then(|id| players.get(id).ok())
                .cloned();
            state.enter(
                &mut commands,
                &mut selection,
                &catalog,
                handle,
                animation,
                playback,
            );
            *mode = ViewerMode::StressTest;
        }
        ViewerMode::StressTest => {
            let playback = state
                .characters
                .iter()
                .find_map(|&id| players.get(id).ok())
                .cloned();
            state.exit(
                &mut commands,
                &mut selection,
                &catalog,
                handle,
                animation,
                playback,
            );
            *mode = ViewerMode::SingleModel;
        }
    }
}

fn compatible_playback(
    player: Option<AnimationPlayer>,
    animation: &VoxelAnimationAsset,
    fallback: &str,
) -> AnimationPlayer {
    let mut player = player.unwrap_or_else(|| AnimationPlayer {
        clip_name: fallback.to_owned(),
        time: 0.0,
        playing: true,
        speed: 1.0,
    });
    if !animation.name_to_index.contains_key(&player.clip_name) {
        player.clip_name = preferred_clip(animation);
    }
    player
}

impl StressTestState {
    pub(super) fn character(&self, index: usize) -> Option<Entity> {
        self.characters.get(index).copied()
    }

    fn enter(
        &mut self,
        commands: &mut Commands,
        selection: &mut ViewerSelection,
        catalog: &LoadedCatalog,
        handle: &Handle<VoxelAnimationAsset>,
        animation: &VoxelAnimationAsset,
        player: Option<AnimationPlayer>,
    ) {
        let playback = compatible_playback(player, animation, "still");
        if let Some(entity) = selection.character.take() {
            commands.entity(entity).despawn();
        }
        let grid = Grid::new(catalog.models.len());
        for (index, (_, model)) in catalog.models.iter().enumerate() {
            let entity = spawn_voxel_character_with_playback(
                commands,
                model.clone(),
                handle.clone(),
                Transform::from_translation(grid.position(index)),
                playback.clone(),
            );
            commands
                .entity(entity)
                .insert((StressTestCharacter, PoseEvaluationPolicy::WhenVisible));
            self.characters.push(entity);
        }
        self.clip_name = playback.clip_name;
        info!("Stress test enabled with {} models", catalog.models.len());
    }

    fn exit(
        &mut self,
        commands: &mut Commands,
        selection: &mut ViewerSelection,
        catalog: &LoadedCatalog,
        handle: &Handle<VoxelAnimationAsset>,
        animation: &VoxelAnimationAsset,
        player: Option<AnimationPlayer>,
    ) {
        let playback = compatible_playback(player, animation, &self.clip_name);
        for entity in self.characters.drain(..) {
            commands.entity(entity).despawn();
        }
        if let Some((_, model)) = catalog.models.get(selection.active) {
            selection.character = Some(spawn_voxel_character_with_playback(
                commands,
                model.clone(),
                handle.clone(),
                Transform::IDENTITY,
                playback,
            ));
        }
        info!("Stress test disabled");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_width_rounds_up_only_after_a_complete_square() {
        assert_eq!(Grid::new(0).columns, 1);
        for side in [1, 16, 4096] {
            assert_eq!(Grid::new(side * side).columns, side);
            assert_eq!(Grid::new(side * side + 1).columns, side + 1);
        }
    }

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "Grid spacing and half-spacing are exactly representable"
    )]
    fn centers_grid_and_preserves_spacing_on_incomplete_rows() {
        assert_eq!(Grid::new(1).position(0), Vec3::ZERO);
        let grid = Grid::new(267);
        assert_eq!((grid.columns, grid.rows), (17, 16));
        assert_eq!(grid.position(0).x, -grid.position(16).x);
        assert_eq!(grid.position(0).z, -grid.position(266).z);
        assert_eq!(grid.position(1) - grid.position(0), Vec3::X * 65.0);
        assert_eq!(grid.position(17) - grid.position(0), Vec3::Z * 65.0);
    }
}
