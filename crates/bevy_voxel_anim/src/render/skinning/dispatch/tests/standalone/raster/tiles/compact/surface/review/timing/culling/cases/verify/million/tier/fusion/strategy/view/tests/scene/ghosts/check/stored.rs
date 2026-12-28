//! 9.4F.1. Independent Standard rasterisers feed one sparse provider.
//! Preserve the two-ghost route as the reference for earlier experiments.
pub(super) mod demand;
mod verify;
use super::*;
use crate::render::test_support::winners::{
    budget,
    directory::{Directory, Pages},
    shaders,
};
use bevy_msaa_oit::experimental::{QueueReplay, TileBatching};

#[derive(Component)]
struct Stored {
    size: UVec2,
    // Positions select an active prefix. The index is a stable instance
    // rank even if the same source asset occurs repeatedly.
    clouds: Vec<State>,
    grant: budget::Grant,
    positions: Vec<Vec3>,
    reverse_bins: bool,
    pages: Option<Pages>,
    pending: Mutex<Vec<wgpu::CommandBuffer>>,
    standalone: RenderPipeline,
    mixed: AtomicBool,
}

impl FragmentProvider for Stored {
    const BINDINGS: Bindings = Bindings {
        last: 2,
        storage: 3,
    };
    const CPU_REPLAY: QueueReplay = shaders::REPLAY;
    const GATHER: Gather = gather_stored;
    const STANDALONE: Standalone = draw_stored;

    fn shader() -> String {
        shaders::stored()
    }
}

fn gather_stored(
    world: &World,
    id: Entity,
    encoder: &mut CommandEncoder,
    layout: &Layout,
) -> Group {
    let stored = world.get::<Stored>(id).unwrap();
    stored.mixed.store(true, Ordering::Relaxed);
    let pages = stored.pages.as_ref().unwrap();
    pages.gather(encoder, |rank| &stored.clouds[rank].runner.stream.saved);
    pages.bind(world.resource::<RenderDevice>(), layout)
}

fn draw_stored(world: &World, id: Entity, encoder: &mut CommandEncoder) {
    let stored = world.get::<Stored>(id).unwrap();
    stored.mixed.store(false, Ordering::Relaxed);
    let pages = stored.pages.as_ref().unwrap();
    pages.gather(encoder, |rank| &stored.clouds[rank].runner.stream.saved);
    draw_surfaces(world, id, encoder, &stored.standalone, |layout| {
        pages.bind(world.resource::<RenderDevice>(), layout)
    });
}

fn prepare_stored(
    host: Res<Host>,
    account: Res<budget::Account>,
    mut views: Query<(&ExtractedView, &mut Stored, &mut ProviderView)>,
) {
    for (view, mut stored, mut provider) in &mut views {
        let stored = &mut *stored;
        assert_eq!(
            view.viewport.zw(),
            stored.size,
            "re-admit the fixture on resize"
        );
        let mut dir = Directory::new(stored.size);
        let mut bounds: Option<URect> = None;
        let pending = stored.pending.get_mut().unwrap();
        assert!(pending.is_empty());
        let n = stored.positions.len();
        for i in 0..n {
            let rank = if stored.reverse_bins { n - 1 - i } else { i };
            let state = &mut stored.clouds[rank];
            let cmd = record_cloud(&host, view, state, stored.positions[rank], 0., |scene| {
                let rect = padded_bounds(scene);
                dir.add(count(rank), rect);
                bounds = Some(bounds.map_or(rect, |other| other.union(rect)));
            });
            pending.push(cmd);
        }
        if stored.reverse_bins {
            pending.reverse();
        }
        provider.set_bounds(bounds);
        // Admit the replacement before retiring the previous directory.
        stored.pages = Some(
            dir.upload(&host.pipes.renderer.gpu, &account, &stored.grant)
                .expect("stored surface fixture exceeds the admitted view or device budget"),
        );
    }
}

fn dispatch_stored(
    view: ViewQuery<(&Stored, &ViewDepthStencilTexture)>,
    host: Res<Host>,
    mut ctx: RenderContext,
) {
    let (stored, depth) = view.into_inner();
    let mut pending = stored.pending.lock().unwrap();
    assert_eq!(pending.len(), stored.positions.len());
    for (cloud, cmd) in stored.clouds.iter().zip(pending.drain(..)) {
        cloud
            .surface
            .snapshot_scene(&host.pipes.renderer.gpu, &mut ctx, depth);
        ctx.add_command_buffer(cmd);
    }
}

fn setup_stored(app: &mut App) {
    app.add_plugins(MsaaOitPlugin);
    app.sub_app_mut(RenderApp)
        .init_resource::<budget::Account>()
        .add_systems(Render, prepare_stored.in_set(RenderSystems::Queue))
        .add_systems(
            Core3d,
            dispatch_stored
                .after(main_opaque_pass_3d)
                .in_set(Core3dSystems::MainPass),
        );
}
