//! A test producer with one premultiplied backing colour per view. It adds
//! one far-plane contribution behind samples containing transparent meshes.
//! It has no standalone work, point buffers or knowledge of the voxel crate.
use super::{App, Component, Entity, MsaaOit, io, shot};
use bevy::render::{
    RenderApp,
    render_resource::{BindGroupEntries, Buffer, BufferInitDescriptor, BufferUsages},
    renderer::RenderDevice,
    sync_world::RenderEntity,
};
use bevy_msaa_oit::experimental::{Bindings, FragmentProvider, Gather, ProviderView, Standalone};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Component)]
struct Backing(Buffer);

static BUILDS: AtomicUsize = AtomicUsize::new(0);

impl FragmentProvider for Backing {
    const BINDINGS: Bindings = Bindings {
        last: 0,
        storage: 1,
    };
    const STANDALONE: Standalone = |_, _, _| {};
    #[expect(
        clippy::unwrap_used,
        reason = "Provider admission requires the backing on this view"
    )]
    const GATHER: Gather = |world, view, _, layout| {
        let backing = &world.get::<Self>(view).unwrap().0;
        world.resource::<RenderDevice>().create_bind_group(
            "per-view backing",
            layout,
            &BindGroupEntries::single(backing.as_entire_binding()),
        )
    };

    fn shader() -> String {
        BUILDS.fetch_add(1, Ordering::Relaxed);
        include_str!("backing.wgsl").into()
    }
}

pub(super) fn verify(app: &mut App, oit: Entity, control: Entity) -> io::Result<()> {
    let render_id = |id| {
        app.world()
            .get::<RenderEntity>(id)
            .map(RenderEntity::id)
            .ok_or_else(|| io::Error::other("missing render view"))
    };
    let views = [render_id(oit)?, render_id(control)?];
    app.world_mut()
        .entity_mut(control)
        .insert(MsaaOit::default());
    let world = app.sub_app_mut(RenderApp).world_mut();
    for (view, green) in views.into_iter().zip([0.5_f32, 0.]) {
        let device = world.resource::<RenderDevice>();
        let source = ProviderView::new::<Backing>(device).map_err(io::Error::other)?;
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("backing colour"),
            contents: bytemuck::bytes_of(&[0., green, 0., 0.5]),
            usage: BufferUsages::STORAGE,
        });
        world.entity_mut(view).insert((source, Backing(buffer)));
    }
    let first = shot(app, oit)?;
    first.check(4, [0; 4]);
    first.check(42, [188, 99, 137, 223]);
    first.check(64, [0, 255, 0, 255]);
    shot(app, control)?.check(42, [188, 0, 137, 223]);
    assert_eq!(BUILDS.load(Ordering::Relaxed), 1);
    for view in views {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .entity_mut(view)
            .remove::<(ProviderView, Backing)>();
    }
    app.world_mut().entity_mut(control).remove::<MsaaOit>();
    Ok(())
}
