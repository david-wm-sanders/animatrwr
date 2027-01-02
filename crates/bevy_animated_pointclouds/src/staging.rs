//! Prepare simple and externally submitted poses in one typed table.
//! Managed slots are separate from the adapter's independently scheduled leases.
use crate::poses::{CloudPose, ExternalPose, PoseError, PoseSlot, PoseTable, Submission};
use bevy::{prelude::*, render::storage::ShaderBuffer};

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CloudSet {
    Lease,
    Stage,
}

#[derive(Component)]
struct Managed<const N: usize> {
    external: bool,
}

type Sources<const N: usize> = (
    Entity,
    Has<CloudPose<N>>,
    Has<ExternalPose<N>>,
    Option<&'static Managed<N>>,
    Has<PoseSlot<N>>,
);
type Relevant<const N: usize> = Or<(With<CloudPose<N>>, With<ExternalPose<N>>, With<Managed<N>>)>;

pub(crate) fn install<const N: usize>(app: &mut App) {
    if app.world().contains_resource::<PoseTable<N>>() {
        return;
    }
    app.init_resource::<PoseTable<N>>().add_systems(
        PostUpdate,
        (
            lease::<N>.in_set(CloudSet::Lease),
            stage::<N>.in_set(CloudSet::Stage),
        ),
    );
}

fn lease<const N: usize>(
    mut commands: Commands,
    mut table: ResMut<PoseTable<N>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    sources: Query<Sources<N>, Relevant<N>>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
) {
    if let Some(device) = device.filter(DetectChanges::is_changed) {
        let limits = device.limits();
        table.configure_renderer(
            limits.max_buffer_size,
            limits.max_storage_buffer_binding_size,
        );
    }
    for (entity, simple, external, managed, slot) in &sources {
        if simple == external {
            if managed.is_some() {
                commands
                    .entity(entity)
                    .remove::<(Managed<N>, PoseSlot<N>)>();
            }
            continue;
        }
        if slot && managed.is_none_or(|m| m.external == external) {
            continue;
        }
        if let Ok((slot, _)) = table.allocate(&mut buffers) {
            commands
                .entity(entity)
                .insert((Managed::<N> { external }, slot));
        } else if managed.is_some() {
            commands
                .entity(entity)
                .remove::<(Managed<N>, PoseSlot<N>)>();
        }
    }
}

type SimpleSources<'w, 's, const N: usize> = Query<
    'w,
    's,
    (Ref<'static, PoseSlot<N>>, Ref<'static, CloudPose<N>>),
    (With<Managed<N>>, Without<ExternalPose<N>>),
>;
fn stage<const N: usize>(
    table: Res<PoseTable<N>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    sources: SimpleSources<N>,
) {
    if sources.is_empty() {
        return;
    }
    let Some((mut buffer, initialized)) = table.prepare(&mut buffers) else {
        return;
    };
    for (slot, pose) in &sources {
        let i = usize::from(slot.index());
        if !slot.is_changed() && !pose.is_changed() && i < initialized {
            continue;
        }
        if let Some(rows) = buffer.cast_slice::<[Mat4; N]>()
            && rows.get(i) != Some(pose.matrices())
            && let Some(row) = buffer
                .cast_slice_mut::<[Mat4; N]>()
                .and_then(|r| r.get_mut(i))
        {
            *row = *pose.matrices();
        }
    }
}

/// Submit by entity after leasing. Each batch validates before the first write.
#[derive(bevy::ecs::system::SystemParam)]
pub struct PoseWriter<'w, 's, const N: usize> {
    table: Res<'w, PoseTable<N>>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
    sources: Query<'w, 's, &'static PoseSlot<N>, (With<ExternalPose<N>>, Without<CloudPose<N>>)>,
}
impl<const N: usize> PoseWriter<'_, '_, N> {
    pub fn submit(&mut self, batch: &[(Entity, &CloudPose<N>, u32)]) -> Result<usize, PoseError> {
        let rows = batch
            .iter()
            .map(|&(entity, pose, required)| {
                let slot = *self.sources.get(entity).map_err(|_| PoseError::Stale)?;
                Ok(Submission {
                    slot,
                    pose,
                    required,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.table.submit(&mut self.buffers, &rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CloudAppExt, SkinnedVoxels, StaticCloud};
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn source_change_and_conflicts_revoke_the_previous_lease() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.try_register_cloud_layout::<StaticCloud>().unwrap();
        app.update();
        assert!(!app.world().contains_resource::<PoseTable<17>>());
        app.try_register_cloud_layout::<SkinnedVoxels<17>>()
            .unwrap();
        let e = app
            .world_mut()
            .spawn(CloudPose::try_new([Mat4::IDENTITY; 17], 12).unwrap())
            .id();
        app.update();
        let first = *app.world().get::<PoseSlot<17>>(e).unwrap();
        let page = app.world().resource::<PoseTable<17>>().buffer().unwrap();
        let buffers = app.world().resource::<Assets<ShaderBuffer>>();
        assert_eq!(
            buffers
                .get(page)
                .unwrap()
                .cast_slice::<[Mat4; 17]>()
                .unwrap()[0],
            [Mat4::IDENTITY; 17]
        );
        app.world_mut().entity_mut(e).insert(ExternalPose::<17>);
        app.update();
        assert!(app.world().get::<PoseSlot<17>>(e).is_none());
        app.world_mut().entity_mut(e).remove::<CloudPose<17>>();
        app.update();
        let pose = CloudPose::try_new([Mat4::IDENTITY; 17], 17).unwrap();
        let world = app.world_mut();

        world
            .run_system_once(move |mut writer: PoseWriter<17>| {
                let row = CloudPose::try_new([Mat4::IDENTITY; 17], 17).unwrap();
                assert_eq!(
                    writer.submit(&[(e, &row, 17), (e, &row, 17)]),
                    Err(PoseError::Duplicate)
                );
                assert_eq!(writer.submit(&[(e, &row, 17)]), Ok(1));
                assert_eq!(writer.submit(&[]), Ok(0));
                assert_eq!(writer.submit(&[(e, &row, 17)]), Ok(0));
            })
            .unwrap();
        world.resource_scope(|world, table: Mut<PoseTable<17>>| {
            let mut buffers = world.resource_mut::<Assets<ShaderBuffer>>();
            assert_eq!(
                table.submit(
                    &mut buffers,
                    &[Submission {
                        slot: first,
                        pose: &pose,
                        required: 1
                    }]
                ),
                Err(PoseError::Stale)
            );
        });
    }
}
