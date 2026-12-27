//! 9.5. Run the 7D hierarchy against a real opaque pass. Each camera has
//! its own mask, depth, bins and surface. Only ordered views of the same
//! pose may share centre storage. Readbacks stay out of timed frames.
mod gates;
mod pyramid;
mod study;
use super::*;
use bevy::{
    camera::Hdr,
    render::{
        renderer::{RenderContext, ViewQuery},
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};
use gates::Gates;
use scene::words;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default)]
enum Skin {
    #[default]
    Staged,
    Shared,
    Fused,
}

#[derive(Clone, Copy, Debug, Default)]
struct Options {
    early: bool,
    skin: Skin,
    audit: bool,
}

#[derive(Component)]
struct Probe(Mutex<Pass>);

struct Pass {
    tier: Tier,
    scratch: Scratch,
    stream: Stream,
    surface: Surface,
    gates: Gates,
    snapshots: pyramid::Snapshots,
    variant: pyramid::Variant,
    coarse: bool,
    flags: Buffer,
    clock: Option<wgpu::QuerySet>,
    frame: u32,
    options: Options,
    step: usize,
}

const STAMPS: u32 = 8;

impl Pass {
    fn new(host: &Host, key: Key, mut tier: Tier, previous: Option<&Scratch>) -> Self {
        let r = &host.pipes.renderer;
        let gpu = &r.gpu;
        let trial = Trial::parse('r');
        tier.style = trial.style;
        tier.trials = vec![trial];
        let poses = tier.poses(&mut crate::PoseSampler::default(), 0);
        let draws = tier.draws(&poses);
        let fixture = &tier.case.fixture;
        let mut scratch = Scratch::with_layers(r, &fixture.points, &draws, 1, 1);
        if let Some(first) = previous {
            assert_eq!(first.starts, scratch.starts);
            scratch.centres = first.centres.clone();
        }
        let sources = r.storage(bytemuck::cast_slice(&fixture.jobs));
        let mut stream = Stream::new(
            r,
            tier.capacity(&gpu.0.limits()),
            &scratch.points,
            &sources,
            &scratch.records[0],
        );
        stream.live.select_traversal(trial.traversal);
        stream.live.select_contour(true);
        scale::atlas::live::stream::offsets::PackedShade::select_scene(
            gpu,
            &mut stream.live,
            &scratch.records[0],
            key.single,
        );
        let surface = Surface::from_stream(gpu, &stream, &scratch, key, true);
        let scenes = tier.scenes(0, &draws, true, &mut Cpu::default());
        let gates = Gates::new(
            &host.pipes,
            &scratch,
            &scenes[0],
            &stream.live.opaque_depth,
            previous.map(|s| &s.masks),
        );
        Self {
            tier,
            scratch,
            stream,
            surface,
            gates,
            snapshots: pyramid::Snapshots::new(gpu, key.single),
            variant: pyramid::Variant::configured("RWR_PYRAMID").unwrap_or_default(),
            coarse: true,
            flags: writable(gpu, 1024),
            clock: None,
            frame: 0,
            options: default(),
            step: 0,
        }
    }

    fn upload(&mut self, gpu: &RenderResources, view: &ExtractedView) -> Plan {
        let poses = self
            .tier
            .poses(&mut crate::PoseSampler::default(), self.step);
        let draws = self.tier.draws(&poses);
        let scenes = self
            .tier
            .scenes(self.step, &draws, true, &mut Cpu::default());
        let scene = &scenes[0];
        let camera = &scene.views[0].camera;
        assert!(
            camera
                .view
                .to_matrix()
                .abs_diff_eq(view.world_from_view.to_matrix(), 0.001)
        );
        assert!(
            camera
                .projection
                .get_clip_from_view()
                .abs_diff_eq(view.clip_from_view, 0.001)
        );
        let mut plans = self.tier.plans(&scenes, &gpu.0.limits(), None);
        self.stream.update(gpu, &plans, || {});
        self.tier
            .paint(&self.stream, gpu, &plans, camera, &draws, self.step);
        let params: Vec<_> = draws
            .iter()
            .enumerate()
            .map(|(i, d)| {
                self.scratch
                    .projection_draw(camera, i, d, count(scene.visible.stride * 32 + i))
            })
            .collect();
        gpu.1
            .write_buffer(&self.gates.params, 0, bytemuck::cast_slice(&params));
        gpu.1
            .write_buffer(&self.gates.poses, 0, bytemuck::cast_slice(&poses));
        if self.options.early {
            let tests = gates::queries(scene);
            self.coarse = self.variant.coarse(&tests);
            gpu.1
                .write_buffer(&self.gates.tests, 0, bytemuck::cast_slice(&tests));
        } else {
            gpu.1.write_buffer(
                &self.scratch.masks,
                0,
                bytemuck::cast_slice(&scene.visible.bits),
            );
        }
        plans.pop().unwrap()
    }

    fn record(
        &mut self,
        gpu: &RenderResources,
        ctx: &mut RenderContext,
        depth: &ViewDepthStencilTexture,
        target: &ViewTarget,
        view: &ExtractedView,
    ) {
        let plan = self.upload(gpu, view);
        let stamp = |e: &mut Encoder, i| {
            if let Some(clock) = &self.clock {
                e.write_timestamp(clock, self.frame * STAMPS + i);
            }
        };
        let gates = &self.gates;
        stamp(ctx.command_encoder(), 0);
        let pipeline = if self.options.early {
            self.snapshots.pipeline(self.variant.reduction)
        } else {
            None
        };
        if let Some(kernel) = pipeline {
            self.surface.snapshot_with(
                gpu,
                ctx,
                depth,
                &self.stream.live.opaque_depth,
                kernel,
                Some(&gates.fine),
            );
        } else {
            self.surface.snapshot_scene(gpu, ctx, depth);
        }
        let e = ctx.command_encoder();
        stamp(e, 1);
        if self.options.early {
            e.clear_buffer(&self.scratch.masks, 0, None);
            if pipeline.is_none() {
                gates.reduce[0].run(e);
            }
            if self.coarse {
                gates.reduce[1].run(e);
            }
        }
        stamp(e, 2);
        if self.options.early {
            gates.select[usize::from(self.coarse)].run(e);
        }
        if matches!(self.options.skin, Skin::Shared)
            && let Some(missing) = &gates.missing
        {
            missing.run(e);
        }
        stamp(e, 3);
        if !matches!(self.options.skin, Skin::Fused) {
            gates.skin.run(e);
        }
        stamp(e, 4);
        // A newly hidden range must not leave last frame's records in the bins.
        e.clear_buffer(&self.scratch.records[0], 0, None);
        if matches!(self.options.skin, Skin::Fused) {
            gates.fused.as_ref().unwrap().run(e);
        } else {
            gates.project.run(e);
        }
        stamp(e, 5);
        self.stream.prepare_bins(e, 0, plan, |_| {});
        self.stream.count(e);
        self.stream
            .draw(e, &mut 0, &mut |_: &mut Encoder| {}, |_: &mut Encoder| {});
        stamp(e, 6);
        composite::present(&self.surface, ctx, depth, target);
        stamp(ctx.command_encoder(), 7);
        self.stream
            .live
            .log_status(ctx.command_encoder(), &self.flags, self.frame);
        if self.options.audit {
            self.surface
                .read_depth(gpu, ctx, depth, self.surface.observed.as_ref().unwrap());
        }
        self.frame += 1;
    }
}

fn record(
    view: ViewQuery<(
        &Probe,
        &ViewDepthStencilTexture,
        &ViewTarget,
        &ExtractedView,
    )>,
    host: Res<Host>,
    mut ctx: RenderContext,
) {
    let (probe, depth, target, camera) = view.into_inner();
    probe
        .0
        .lock()
        .unwrap()
        .record(&host.pipes.renderer.gpu, &mut ctx, depth, target, camera);
}

#[test]
#[ignore = "Requires the GPU benchmark supervisor, vanilla models and grid draw orders"]
fn verify_bevy_occlusion() {
    configured_case(
        |app| {
            app.sub_app_mut(RenderApp).add_systems(
                Core3d,
                record
                    .in_set(Core3dSystems::MainPass)
                    .after(main_opaque_pass_3d)
                    .before(main_transmissive_pass_3d)
                    .before(main_transparent_pass_3d),
            );
        },
        study::run,
    );
}
