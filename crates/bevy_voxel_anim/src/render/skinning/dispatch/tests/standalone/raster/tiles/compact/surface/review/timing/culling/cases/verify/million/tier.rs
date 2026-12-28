//! Stage 8C. Independent clocks and shared geometry. All actor slots are
//! global, but centres, job destinations and projected ranks restart per page.
mod breakdown;
mod fusion;
mod review;
mod selector;
mod signals;
mod waves;
use super::*;
use crate::render::test_support::scale::chunks;
use breakdown::{Bins, Cpu};
use review::Review;
use scale::atlas::{
    RasterTiles, Style, Traversal,
    live::stream::{Capacity, CountVariants, ScatterVariants, Stream},
};

// Only the integration test borrows live GPU inputs. The benchmark owns
// its pages and can freely rotate pose rows between samples.
struct Resident {
    points: Buffer,
    poses: Buffer,
    revision: u64,
    row: crate::render::Character,
}

struct Tier {
    resident: Option<Resident>,
    raster: RasterTiles,
    review: Review,
    style: Style,
    case: Case,
    pages: usize,
    size: UVec2,
    expansion: f32,
    trials: Vec<Trial>,
}

impl Tier {
    fn load() -> Self {
        if let Ok(name) = std::env::var("RWR_CONTOUR_SCENE") {
            return Review::load(&name);
        }
        let pages = std::env::var("RWR_PAGES").unwrap().parse().unwrap();
        let (scale, expansion) = match pages {
            1 => (HD, 1.),
            5 => (HD * 2, 2.),
            10 => (UVec2::new(5376, 3024), 2.8),
            _ => panic!("unqualified tier"),
        };
        let size = if std::env::var_os("RWR_FIXED_DENSITY").is_some() {
            scale
        } else {
            HD
        };
        let (shape, default_mode) = match std::env::var("RWR_SCALE").as_deref() {
            Ok("Dense") => (Shape::Dense, Mode::Persistent),
            Ok("Many") => (Shape::Many, Mode::Batched),
            _ => panic!("expected Dense or Many"),
        };
        // Hold geometry fixed when testing whether fusion depends on the
        // projection dispatch shape. Mixed trials choose their own table layout below.
        let mode = match std::env::var("RWR_TIER_PROJECTION").as_deref() {
            Ok("persistent") => Mode::Persistent,
            Ok("batched") => Mode::Batched,
            Err(std::env::VarError::NotPresent) => default_mode,
            _ => panic!("expected persistent or batched projection"),
        };
        let (model, clip) = running_cowboy();
        let fixture = Fixture::scaled(count(pages) * 1_000_000, shape, Geometry::Shared);
        let name = format!("{pages}M-{shape:?}-{}", size.x);
        eprintln!("tier,{name},{}", fixture.jobs.len());
        let case = Case {
            model,
            clip,
            name,
            fixture,
            mode,
            motion: Motion::Fixed,
            overlap: std::env::var_os("RWR_CROSS_PAGE").is_some(),
        };
        Self {
            resident: None,
            raster: RasterTiles::Eight,
            style: Style::Classic,
            review: Review::Scale,
            case,
            pages,
            size,
            expansion,
            trials: Trial::sequence(),
        }
    }

    fn oracle(&self, step: usize) -> check::Oracle {
        let mut audit = check::Oracle::new(self.size).with_style(self.style);
        if !matches!(self.review, Review::Scale) {
            audit.review(self.review.opacity(step));
        }
        if std::env::var_os("RWR_SAMPLE_WORK").is_some() {
            audit.with_work()
        } else {
            audit
        }
    }

    fn verify(
        &self,
        gpu: &RenderResources,
        live: &Live,
        step: usize,
        audit: Option<check::Oracle>,
        label: &str,
    ) {
        let pilot = audit.is_some();
        let overlap = check::image(gpu, &live.output, self.size, step, audit);
        if pilot && !matches!(self.review, Review::Scale) {
            review::capture(gpu, live, label, step);
        }
        if pilot
            && (self.case.overlap || matches!(self.review, Review::Cowboy { action: true, .. }))
        {
            assert!(overlap > 0);
        }
    }

    fn labels(&self) -> Vec<usize> {
        let mut labels = [SKIN, PROJECT_VIEW, BIN, SHADE_VIEW, GATHER].repeat(self.pages);
        labels.push(RESOLVE);
        labels
    }

    fn per_page(&self) -> usize {
        self.case.fixture.jobs.len() / self.pages
    }

    fn draws(&self, poses: &[[Mat4; MAX_BONES]]) -> Vec<Instance> {
        let mut draws = self.case.fixture.draws(poses, false);
        if self.case.overlap {
            // Put an actor from the next page over the first one. Resolve
            // must preserve both, even when their source points are shared.
            assert!(self.pages > 1);
            draws[self.per_page()].world.w_axis = draws[0].world.w_axis + Vec4::new(4., 0., 2., 0.);
        }
        draws
    }

    fn scenes<'a>(
        &self,
        step: usize,
        draws: &'a [Instance],
        cull: bool,
        cpu: &mut Cpu,
    ) -> Vec<Scene<'a>> {
        draws
            .chunks_exact(self.per_page())
            .zip(self.case.fixture.bounds.chunks_exact(self.per_page()))
            .enumerate()
            .map(|(page, (chunk, bounds))| {
                let mut camera = self.review.camera(step);
                camera.size = self.size;
                if self.pages > 1 {
                    camera.projection.fov =
                        2. * ((camera.projection.fov * 0.5).tan() * self.expansion).atan();
                }
                let actors = posed_bounds(chunk, bounds);
                cpu.mark(|c| &mut c.bounds);
                let mut eligible = self.review.eligibility(chunk.len(), step);
                if self.case.name == "switch-pages" {
                    // Alternate which page crosses the threshold. Exercise
                    // both repeated choices and changes within one encoder.
                    let short = [[true, false], [false, true], [true, true], [false, false]];
                    if short[step % PHASE_COUNT][page] {
                        eligible[4..].fill(false);
                    }
                }
                let scene =
                    Scene::with_culling(chunk, actors, vec![View::new(camera, eligible)], cull);
                if matches!(self.review, Review::Scale) {
                    assert_eq!(scene.counts(0), (chunk.len(), 1_000_000));
                }
                cpu.mark(|c| &mut c.selection);
                scene
            })
            .collect()
    }

    fn request(&self, scene: &Scene, slot: usize) -> scale::atlas::Request {
        let mut request = paged::request(scene, slot);
        // The live camera has already padded its reservation for contours.
        if let Review::Offscreen { region, .. } = self.review {
            request.pixels = region;
        } else if self.style.filtered() {
            let pad = UVec2::splat(4);
            request.pixels.min = request.pixels.min.saturating_sub(pad);
            request.pixels.max = (request.pixels.max + pad).min(self.size);
        }
        request
    }

    fn plans(
        &self,
        scenes: &[Scene],
        limits: &wgpu::Limits,
        bins: Option<&selector::Bins>,
    ) -> Vec<Plan> {
        let estimate = bins.map_or(selector::Estimate::Off, selector::Bins::estimate);
        assert_eq!(scenes.len(), self.pages);
        scenes
            .iter()
            .enumerate()
            .map(|(i, scene)| {
                let mut load = scale::atlas::live::PageLoad::default();
                let requests: Vec<_> = (0..self.per_page())
                    .map(|slot| {
                        let mut request = self.request(scene, slot);
                        estimate.accumulate(&mut load, &scene.visible, 0, slot, &request);
                        request.actor += count(i * self.per_page());
                        request
                    })
                    .collect();
                let mut plan = Plan::for_style(self.size, &requests, limits, self.style);
                plan.visible = (estimate != selector::Estimate::Off).then_some(load);
                if matches!(
                    self.review,
                    Review::Cowboy { .. } | Review::Offscreen { .. }
                ) {
                    plan.reserve_close_up(limits);
                }
                if self.raster.bins() != RasterTiles::Eight {
                    plan.subdivide(self.raster.bins(), limits);
                }
                plan
            })
            .collect()
    }

    fn paint(
        &self,
        stream: &Stream,
        gpu: &RenderResources,
        plans: &[Plan],
        camera: &Camera,
        draws: &[Instance],
        step: usize,
    ) {
        if matches!(self.review, Review::Cowboy { .. }) {
            stream.live.opacity(gpu, self.review.opacity(step));
        }
        if !self.style.filtered() {
            return;
        }
        // The paint table uses global actor IDs, even though each page
        // projects only its local slice of draws.
        assert_eq!(draws.len(), self.case.fixture.jobs.len());
        stream.paint(gpu, plans, |i| {
            (
                self.actor_paint(camera, &draws[i], i, step),
                draws[i].flags & crate::render::FLAG_BONE_COLOR != 0,
            )
        });
    }

    fn actor_paint(&self, camera: &Camera, draw: &Instance, i: usize, step: usize) -> [u32; 4] {
        let near = camera.projection.near;
        let point =
            half::f16::from_bits(u16::try_from(draw.widths & 0xffff).unwrap()).to_f32() * 0.1;
        // The review cowboy is translated by its rest centre. The synthetic
        // patches and frozen grid use the actor origin as the reference.
        let centre = match self.review {
            Review::Cowboy { .. } => draw
                .world
                .transform_point3(self.case.model.rest_pose_center),
            _ => draw.world.w_axis.truncate(),
        };
        let depth = (centre - camera.view.translation).dot(*camera.view.forward());
        let focal = f32::from(u16::try_from(camera.size.y).unwrap()) * 0.5
            / (camera.projection.fov * 0.5).tan();
        let width = crate::render::standard::outline_width(point * focal / depth.max(near));
        let action = matches!(self.review, Review::Cowboy { action: true, .. });
        let glow = if action && i == 0 { 0 } else { 0xffff_d240 };
        if action && i == 0 && !step.is_multiple_of(PHASE_COUNT) {
            let pulse: [f32; 4] = [1.25, 2., 4., 2.];
            [
                pulse[step % PHASE_COUNT].to_bits(),
                near.to_bits(),
                0xff00_00ff,
                glow,
            ]
        } else {
            let ink = self
                .resident
                .as_ref()
                .map_or(0xff00_0000, |source| source.row.packed_outline_color);
            [width.to_bits(), near.to_bits(), ink, glow]
        }
    }
    fn job_capacity(&self) -> u32 {
        let limit = self.trials.iter().map(|trial| trial.chunk).min().unwrap();
        self.case
            .fixture
            .jobs
            .chunks_exact(self.per_page())
            .map(|rows| chunks::groups(rows, limit))
            .max()
            .unwrap()
    }

    fn animate(
        &self,
        sampler: &mut crate::PoseSampler,
        step: usize,
        trace: bool,
        now: Instant,
    ) -> (Vec<[Mat4; MAX_BONES]>, Cpu) {
        if matches!(self.review, Review::Grid { .. }) {
            let poses = self.poses(sampler, step);
            let mut parts = if trace {
                Cpu::start(now)
            } else {
                Cpu::default()
            };
            parts.mark(|p| &mut p.sample);
            (poses, parts)
        } else {
            breakdown::animate(&self.case, sampler, step, trace, now)
        }
    }

    fn poses(&self, sampler: &mut crate::PoseSampler, step: usize) -> Vec<[Mat4; MAX_BONES]> {
        if let Review::Grid { poses, .. } = &self.review {
            poses[step % poses.len()].clone()
        } else {
            self.case.animate(sampler, step)
        }
    }

    fn capacity(&self, limits: &wgpu::Limits) -> Capacity {
        self.planned_capacity(limits).0
    }

    fn planned_capacity(&self, limits: &wgpu::Limits) -> (Capacity, (u64, u64)) {
        let mut sampler = crate::PoseSampler::default();
        let fixture = &self.case.fixture;
        let mut frames = Vec::new();
        for step in 0..PHASE_COUNT {
            let poses = self.poses(&mut sampler, step);
            assert_eq!(poses.len(), fixture.jobs.len());
            let draws = self.draws(&poses);
            frames.push(self.plans(
                &self.scenes(step, &draws, true, &mut Cpu::default()),
                limits,
                None,
            ));
        }
        let cap = Capacity::new(frames);
        let charges = cap.validate(
            limits,
            size_of_val(&*fixture.packed) as u64,
            fixture.jobs.len() as u64 * size_of::<[Mat4; MAX_BONES]>() as u64,
            chunks::buffer_bytes(self.job_capacity(), limits),
            CEILING,
        );
        (cap, charges)
    }
}

struct PageInputs<'a> {
    scenes: &'a [Scene<'a>],
    plans: Vec<Plan>,
    jobs: &'a [[u32; 4]],
    step: usize,
    bins: Option<&'a Bins>,
    sample: usize,
}

use super::Projection as TrialProjection;

struct Batch {
    skin: BindGroup,
    jobs: Buffer,
    chunks: chunks::Jobs,
    projection: Projection,
}

impl Batch {
    fn new(
        pipes: &Pipelines,
        scratch: &Scratch,
        bones: &Buffer,
        chunk: &[Instance],
        dispatch: Option<table::Dispatch>,
        capacity: u32,
        counts: Option<&ProjectCount>,
    ) -> Self {
        let r = &pipes.renderer;
        let gpu = &r.gpu;
        let job_bytes = chunks::buffer_bytes(capacity, &gpu.0.limits());
        let jobs = writable(gpu, job_bytes);
        let skin = bind(
            gpu,
            r.skin.as_ref().unwrap(),
            &[
                (0, &scratch.points),
                (1, bones),
                (2, &jobs),
                (3, &scratch.centres),
            ],
        );
        let projection = if let Some(dispatch) = dispatch {
            Projection::Table(
                table::Table::with_counts(pipes, scratch, chunk, dispatch, counts).unwrap(),
            )
        } else {
            Projection::Persistent(bindings::Persistent::with_counts(
                pipes, scratch, chunk, counts,
            ))
        };
        Self {
            skin,
            jobs,
            chunks: chunks::Jobs::new(capacity),
            projection,
        }
    }

    fn prepare<'p>(
        &mut self,
        pipes: &'p Pipelines,
        scratch: &Scratch,
        scene: &Scene,
        rows: &[[u32; 4]],
        cpu: &mut Cpu,
    ) -> Replay<'p> {
        let gpu = &pipes.renderer.gpu;
        let skin_rows = self.chunks.prepare(rows);
        cpu.mark(|c| &mut c.job_prep);
        gpu.1
            .write_buffer(&self.jobs, 0, bytemuck::cast_slice(skin_rows));
        cpu.mark(|c| &mut c.job_write);
        let mut replay = Replay::default();
        replay.pass(
            SKIN,
            pipes.renderer.skin.as_ref().unwrap(),
            self.skin.clone(),
            count(skin_rows.len()),
        );
        match &mut self.projection {
            Projection::Persistent(slots) => {
                slots.project(pipes, scratch, scene, &mut replay);
            }
            Projection::Table(table) => {
                table.project(pipes, scratch, scene, &mut replay);
            }
            Projection::Fresh => unreachable!(),
        }
        // Table/slot packing includes its own projection buffer writes.
        cpu.mark(|c| &mut c.projection);
        replay
    }
}

// P/A = 8C, p/a = per pixel, B/b = split candidates, K/k = packed.
// Each pair selects posed culling first, then all actors on the same page.
// 1..5 select the packed comparison at increasing skinning chunk sizes.
#[derive(Clone, Copy)]
struct Trial {
    batch: Option<table::Dispatch>,
    fused: bool,
    style: Style,
    chunk: u32,
    cull: bool,
    traversal: Traversal,
    breakdown: bool,
    label: &'static str,
}

impl Trial {
    fn sequence() -> Vec<Self> {
        let sequence = std::env::var("RWR_TIER_ORDER").unwrap_or_default();
        if sequence.is_empty() {
            return vec![Self::parse('P')];
        }
        let detail = std::env::var_os("RWR_BIN_DETAIL").is_some();
        sequence
            .chars()
            .map(|mode| {
                let mut trial = Self::parse(mode);
                trial.breakdown |= detail;
                trial
            })
            .collect()
    }

    // Gameplay defaults to ranges. Keep explicit comparison variants and
    // the fused shader's original bindings intact. The control uses the
    // scene's per-actor path, including visibility masks for mixed motion.
    fn select_grid_projection(&mut self, projection: Option<&str>) {
        let default = match projection {
            None | Some("ranges") => Some(table::Dispatch::Ranges),
            Some("batched") => Some(table::Dispatch::Padded),
            Some("control") => None,
            _ => panic!("expected ranges, batched or control for grid projection"),
        };
        if !self.fused && self.batch.is_none() {
            self.batch = default;
        }
    }

    fn parse(mode: char) -> Self {
        let (chunk, label) = match mode {
            '1' => (128, "chunk-128"),
            '2' => (512, "chunk-512"),
            '3' => (1024, "chunk-1024"),
            '4' => (2048, "chunk-2048"),
            'M' => (2048, "main"),
            'T' => (2048, "standard-padded"),
            't' => (2048, "standard-reject-padded"),
            'R' => (2048, "standard-ranges"),
            'r' => (2048, "standard-reject-ranges"),
            'u' => (2048, "enhanced-reject-ranges"),
            'F' => (2048, "standard-fused"),
            'f' => (2048, "standard-reject-fused"),
            'H' => (2048, "enhanced-reject-fused"),
            'S' => (2048, "standard"),
            'E' => (2048, "enhanced"),
            's' => (2048, "standard-reject"),
            'e' => (2048, "enhanced-reject"),
            'C' => (2048, "standard-compact"),
            'G' => (2048, "enhanced-compact"),
            '5' => (4096, "chunk-4096"),
            _ => (u32::MAX, ""),
        };
        if chunk != u32::MAX {
            return Self {
                batch: match mode {
                    't' | 'T' => Some(table::Dispatch::Padded),
                    'r' | 'R' | 'u' => Some(table::Dispatch::Ranges),
                    _ => None,
                },
                fused: matches!(mode, 'F' | 'f' | 'H'),
                style: match mode {
                    'M' => Style::Main,
                    'S' | 'F' | 'T' | 'R' => Style::Standard,
                    'E' => Style::Enhanced,
                    's' | 'f' | 't' | 'r' => Style::StandardReject,
                    'e' | 'H' | 'u' => Style::EnhancedReject,
                    'C' => Style::StandardCompact,
                    'G' => Style::EnhancedCompact,
                    _ => Style::Classic,
                },
                chunk,
                label,
                traversal: Traversal::Packed,
                cull: true,
                breakdown: false,
            };
        }
        let (traversal, label) = match mode {
            'P' => (Traversal::Sample, "posed"),
            'A' => (Traversal::Sample, "all"),
            'p' => (Traversal::Pixel, "posed-pixel"),
            'a' => (Traversal::Pixel, "all-pixel"),
            'B' => (Traversal::Split, "posed-split"),
            'b' => (Traversal::Split, "all-split"),
            // D keeps K's wall pass and instruments only the detailed replay.
            'D' => (Traversal::Packed, "posed-breakdown"),
            'K' => (Traversal::Packed, "posed-packed"),
            'k' => (Traversal::Packed, "all-packed"),
            _ => panic!("unknown trial {mode}"),
        };
        Self {
            style: Style::Classic,
            batch: None,
            fused: false,
            chunk,
            traversal,
            label,
            cull: matches!(mode, 'P' | 'p' | 'B' | 'K' | 'D'),
            breakdown: mode == 'D',
        }
    }
}

#[test]
fn grid_defaults_to_ranges_without_replacing_controls() {
    use table::Dispatch::{Padded, Ranges};
    let select = |mode, projection| {
        let mut trial = Trial::parse(mode);
        trial.select_grid_projection(projection);
        trial.batch
    };
    for mode in ['P', 'S', 's', 'e'] {
        assert_eq!(select(mode, None), Some(Ranges));
        assert!(select(mode, Some("control")).is_none());
        assert_eq!(select(mode, Some("batched")), Some(Padded));
    }
    assert_eq!(select('t', None), Some(Padded));
    assert_eq!(select('r', Some("control")), Some(Ranges));
    assert!(select('f', None).is_none());
}

struct Runner {
    scratch: Scratch,
    bones: Buffer,
    batches: Vec<Batch>,
    stream: Stream,
    bins: Option<selector::Bins>,
    fused: bool,
    status: Buffer,
    split_flags: Option<Buffer>,
}

impl Runner {
    fn new(tier: &Tier, pipes: &Pipelines, trial: Trial) -> Self {
        let fused = trial.fused;
        assert!(
            !fused
                || (std::env::var_os("RWR_WAVE_AUDIT").is_none()
                    && std::env::var_os("RWR_WAVE_COUNT").is_none()),
            "wave trials require split counting"
        );
        let r = &pipes.renderer;
        let gpu = &r.gpu;
        let cap = tier.capacity(&gpu.0.limits());
        let fixture = &tier.case.fixture;
        let poses = tier.poses(&mut crate::PoseSampler::default(), 0);
        let draws = tier.draws(&poses);
        if let Some(dispatch) = trial.batch {
            let widths = draws[..tier.per_page()]
                .iter()
                .map(|d| count(d.points.len()).div_ceil(THREADS));
            let padded = widths.clone().max().unwrap() * count(tier.per_page());
            let jobs = widths.sum::<u32>();
            eprintln!("projection_layout,{dispatch:?}");
            eprintln!("projection_page,{},{padded},{jobs}", tier.per_page());
        }
        let first = &draws[..tier.per_page()];
        let layers = tier.style.layers();
        let (scratch, bones) = if let Some(source) = &tier.resident {
            (
                Scratch::with_buffer(r, source.points.clone(), first, 1, layers),
                source.poses.clone(),
            )
        } else {
            (
                Scratch::with_layers(r, &fixture.points, first, 1, layers),
                writable(gpu, size_of_val(poses.as_slice()) as u64),
            )
        };
        let sources = r.storage(bytemuck::cast_slice(&fixture.jobs));
        let stream = Stream::new(r, cap, &scratch.points, &sources, &scratch.records[0]);
        let counts = fused.then(|| stream.project_count(gpu, tier.case.mode == Mode::Batched));
        let capacity = tier.job_capacity();
        let dispatch = trial.batch.or(match tier.case.mode {
            Mode::Batched => Some(table::Dispatch::Padded),
            Mode::Table => Some(table::Dispatch::Individual),
            _ => None,
        });
        let batches = draws
            .chunks_exact(tier.per_page())
            .map(|chunk| {
                Batch::new(
                    pipes,
                    &scratch,
                    &bones,
                    chunk,
                    dispatch,
                    capacity,
                    counts.as_ref(),
                )
            })
            .collect();
        let status = writable(gpu, 4 * u64::from(count((WARM + 2 * N) * tier.pages)));
        Self {
            scratch,
            bones,
            batches,
            stream,
            bins: None,
            fused,
            split_flags: None,
            status,
        }
    }

    fn upload_poses(
        &self,
        gpu: &RenderResources,
        tier: &Tier,
        poses: &mut [[Mat4; MAX_BONES]],
        step: usize,
        parts: &mut Cpu,
    ) -> Vec<[u32; 4]> {
        assert!(
            tier.resident.is_none(),
            "never upload benchmark poses into a plugin buffer"
        );
        let shift = step % poses.len();
        poses.rotate_right(shift);
        parts.mark(|c| &mut c.remap);
        gpu.1
            .write_buffer(&self.bones, 0, bytemuck::cast_slice(poses));
        parts.mark(|c| &mut c.uploads);
        let mut jobs = tier.case.fixture.jobs.clone();
        for job in &mut jobs {
            job[1] %= 1_000_000;
            job[3] = count((job[3] as usize + shift) % poses.len());
        }
        parts.mark(|c| &mut c.remap);
        jobs
    }

    fn encode_pages(
        &mut self,
        pipes: &Pipelines,
        input: PageInputs,
        mut e: Encoder,
        mut mark: impl FnMut(&mut Encoder),
        parts: &mut Cpu,
        audit: &mut Option<check::Oracle>,
    ) -> Encoder {
        let gpu = &pipes.renderer.gpu;
        let PageInputs {
            scenes,
            plans,
            jobs,
            step,
            bins,
            sample,
        } = input;
        let pages = plans.len();
        let per_page = jobs.len() / pages;
        let mut offset = 0;
        parts.mark(|c| &mut c.encode);
        for (i, plan) in plans.into_iter().enumerate() {
            let batch = &mut self.batches[i];
            if let Some(bins) = &mut self.bins {
                bins.select(&mut self.stream.live, batch, i, plan.visible);
                if audit.is_some() {
                    bins.report(step, i, &plan, &scenes[i], batch, &self.stream.live);
                }
            }
            let first = i * per_page;
            let rows = &jobs[first..first + per_page];
            let replay = batch.prepare(pipes, &self.scratch, &scenes[i], rows, parts);
            if audit.is_some()
                && let Projection::Table(table) = &batch.projection
            {
                table.report_groups(step, i, plan.actor_groups());
            }
            let mut bin = breakdown::stamper(bins, sample, i);
            if self.fused {
                // Count directly after skinning, once the correct directory
                // is installed. Both clocks include this combined dispatch.
                let [skin, project_count] = replay.steps.as_slice() else {
                    unreachable!("expected skinning and projection")
                };
                skin(&mut e, &mut mark);
                self.stream.prepare_bins(&mut e, i, plan, &mut bin);
                project_count(&mut e, &mut mark);
            } else {
                replay.run(&mut e, &mut mark);
                self.stream.prepare_bins(&mut e, i, plan, &mut bin);
                match &batch.projection {
                    Projection::Table(table) => table.count_bins(&self.stream, &mut e),
                    _ => self.stream.count(&mut e),
                }
            }
            self.stream.draw(&mut e, &mut offset, &mut mark, bin);
            if self.stream.delivery.raw() {
                self.stream
                    .restore_colour(gpu, &mut e, offset, audit.is_some());
            }
            self.stream
                .live
                .log_status(&mut e, &self.status, count(step * pages + i));
            parts.mark(|c| &mut c.encode);
            // Pilots inspect each rank before recycling the scratch.
            // Timed frames submit the complete view once.
            if let Some(oracle) = audit {
                gpu.1.submit([e.finish()]);
                let hash = blake3::hash(&read_buffer(gpu, &self.scratch.centres));
                eprintln!("centres,{step},{i},{hash}");
                oracle.page(
                    gpu,
                    &self.scratch.records[0],
                    rows,
                    first,
                    &self.stream.live,
                );
                if self.stream.live.filtered() {
                    oracle.filtered(gpu, &self.stream, offset, first);
                }
                e = gpu.0.create_command_encoder(&default());
            }
        }
        self.stream.resolve(&mut e);
        mark(&mut e);
        e
    }

    fn select_jobs(&mut self, tier: &Tier, trial: Trial) -> bool {
        let pages = tier.case.fixture.jobs.chunks_exact(tier.per_page());
        for (batch, rows) in self.batches.iter_mut().zip(pages) {
            batch.chunks.select(rows, trial.chunk);
        }
        let jobs = chunks::groups(&tier.case.fixture.jobs, trial.chunk);
        eprintln!("jobs,{},{jobs},{}", trial.label, u64::from(jobs) * 16);
        tier.trials.iter().any(|t| t.chunk != u32::MAX)
    }

    fn run(&mut self, app: &mut App, pipes: &Pipelines, tier: &Tier, trial: Trial, pilot: bool) {
        self.run_with_poses(app, pipes, tier, trial, pilot, None);
    }

    fn run_with_poses(
        &mut self,
        app: &mut App,
        pipes: &Pipelines,
        tier: &Tier,
        trial: Trial,
        pilot: bool,
        mut workers: Option<&mut crate::animation::parallel::Workers>,
    ) {
        let gpu = &pipes.renderer.gpu;
        let measure_jobs = self.select_jobs(tier, trial);
        let labels = tier.labels();
        let phases = labels.len();
        let mut clock = Clock::phases(gpu, labels);
        let mut sampler = crate::PoseSampler::default();
        let mut cpu = Vec::new();
        let bins = (trial.breakdown && !pilot).then(|| Bins::new(gpu, tier.pages));
        let mut setup = Vec::new();
        let start = gpu_benchmark::completed(app);
        let frames = if pilot { PHASE_COUNT } else { WARM + 2 * N };
        self.stream.live.select_traversal(trial.traversal);
        for step in 0..frames {
            let detailed = step >= WARM + N;
            let sample = step.saturating_sub(WARM) % N;
            let base = sample * (phases + 3) + usize::from(detailed) * 2;
            let stamp = |e: &mut Encoder, index| {
                if step >= WARM {
                    e.write_timestamp(&clock.queries, count(base + index));
                }
            };
            let now = Instant::now();
            let trace = trial.breakdown && (detailed || pilot);
            let (mut poses, mut parts) = if let Some(pool) = workers.as_deref_mut() {
                breakdown::parallel_poses(&tier.case, pool, step, trace, now)
            } else {
                tier.animate(&mut sampler, step, trace, now)
            };
            let pose_ns = now.elapsed().as_nanos();
            if detailed && measure_jobs && !trace {
                parts = Cpu::start(Instant::now());
            }
            let draws = tier.draws(&poses);
            parts.mark(|c| &mut c.draws);
            let scenes = tier.scenes(step, &draws, trial.cull, &mut parts);
            if pilot && matches!(tier.review, Review::Grid { .. }) {
                review::report_selection(step, &scenes[0]);
            }
            self.prepare_tiles(tier, gpu, &scenes[0], step, pilot);
            let plans = tier.plans(&scenes, &gpu.0.limits(), self.bins.as_ref());
            parts.mark(|c| &mut c.plans);
            self.stream
                .update(gpu, &plans, || parts.mark(|c| &mut c.links));
            let camera = &scenes[0].views[0].camera;
            tier.paint(&self.stream, gpu, &plans, camera, &draws, step);
            parts.mark(|c| &mut c.uploads);
            let jobs = self.upload_poses(gpu, tier, &mut poses, step, &mut parts);
            let mut e = gpu.0.create_command_encoder(&default());
            stamp(&mut e, 0);
            let mut index = 0;
            let mut mark = |e: &mut Encoder| {
                index += 1;
                if detailed {
                    stamp(e, index);
                }
            };
            let mut audit = pilot.then(|| tier.oracle(step));
            let input = PageInputs {
                scenes: &scenes,
                plans,
                jobs: &jobs,
                step,
                bins: bins.as_ref().filter(|_| detailed),
                sample,
            };
            e = self.encode_pages(pipes, input, e, &mut mark, &mut parts, &mut audit);
            assert_eq!(index, phases);
            if !detailed {
                stamp(&mut e, 1);
            }
            let command = e.finish();
            let encode_ns = now.elapsed().as_nanos();
            parts.mark(|c| &mut c.encode);
            gpu.1.submit([command]);
            if detailed && (trial.breakdown || measure_jobs) {
                // Isolate host queue submission in the diagnostic replay.
                // The serial pass still measures through the GPU drain.
                parts.mark(|c| &mut c.submit);
                setup.push(parts);
            }
            app.update();
            let wall = now.elapsed().as_nanos();
            if (WARM..WARM + N).contains(&step) {
                clock.wall.push(wall);
                cpu.push((pose_ns, encode_ns));
            }
            if !pilot && step == 0 {
                eprintln!("reveal,{},{wall}", trial.label);
            }
            if step < PHASE_COUNT {
                tier.verify(gpu, &self.stream.live, step, audit, trial.label);
            }
        }
        assert_eq!(gpu_benchmark::completed(app) - start, count(frames));
        assert!(words(gpu, &self.status).iter().all(|&s| s == 0));
        if !pilot {
            let name = &tier.case.name;
            breakdown::report(gpu, name, trial.label, &clock, &cpu, bins.as_ref(), &setup);
        }
    }
}

#[test]
#[ignore = "CPU preflight for one RWR_PAGES and RWR_SCALE tier"]
fn preflight_tier() {
    let limits = wgpu::Limits {
        max_storage_buffer_binding_size: CEILING,
        max_buffer_size: CEILING,
        ..default()
    };
    Tier::load().capacity(&limits);
}

// A/A first, then four paired blocks. Reverse each order to expose drift.
// Repeat both controls in each block so that a faster count can be compared
// with direct writes and with the cost of the first election alone.
const WAVE_BLOCKS: [[usize; 7]; 4] = [
    [0, 0, 1, 1, 2, 3, 4],
    [4, 3, 2, 1, 1, 0, 0],
    [0, 0, 1, 1, 4, 2, 3],
    [3, 2, 4, 1, 1, 0, 0],
];

#[test]
#[ignore = "Plan 38 supervised count timings for a single split projection trial"]
fn profile_wave_counts() {
    assert!(std::env::var_os("RWR_WAVE_COUNT").is_none());
    profile_wave_bins::<false>();
}

#[test]
#[ignore = "Plan 38 supervised direct and grouped scatter with two-round counting"]
fn profile_wave_scatter() {
    assert_eq!(std::env::var("RWR_WAVE_COUNT").as_deref(), Ok("2"));
    profile_wave_bins::<true>();
}

fn profile_wave_bins<const SCATTER: bool>() {
    for flag in ["RWR_WAVE_AUDIT", "RWR_TIER_PILOT", "RWR_SAMPLE_WORK"] {
        assert!(
            std::env::var_os(flag).is_none(),
            "unset {flag} before timing"
        );
    }
    profile(|app, pipes| {
        let mut tier = Tier::load();
        let &[trial] = tier.trials.as_slice() else {
            panic!("select one projection and style for the binning comparison");
        };
        assert!(
            trial.breakdown && !trial.fused,
            "set RWR_BIN_DETAIL with split counting"
        );
        tier.style = trial.style;
        let mut runner = Runner::new(&tier, pipes, trial);
        if SCATTER {
            let variants = ScatterVariants::new(
                &pipes.renderer.gpu,
                &runner.stream.live,
                &runner.scratch.records[0],
            );
            // Four A/A pairs, then eight matched pairs in both orders.
            let mut run = |block, grouped| {
                variants.select(&mut runner.stream.live, grouped);
                let cap = if grouped { 2 } else { 0 };
                eprintln!("scatter_trial,{block},{cap},{}", trial.label);
                runner.run(app, pipes, &tier, trial, false);
            };
            for _ in 0..8 {
                run(0, false);
            }
            for block in 1..=8 {
                let reverse = block % 2 == 0;
                run(block, reverse);
                run(block, !reverse);
            }
            return;
        }
        let counters = CountVariants::new(
            &pipes.renderer.gpu,
            &runner.stream.live,
            &runner.scratch.records[0],
        );
        let mut run = |block, cap| {
            counters.select(&mut runner.stream.live, cap);
            eprintln!("wave_trial,{block},{cap},{}", trial.label);
            runner.run(app, pipes, &tier, trial, false);
        };
        for _ in 0..8 {
            run(0, 0);
        }
        for (index, order) in WAVE_BLOCKS.iter().enumerate() {
            for &cap in order {
                run(index + 1, cap);
            }
        }
    });
}

#[test]
#[ignore = "8C supervised pilot or paired full-detail playback"]
fn profile_tier() {
    profile(|app, pipes| {
        let mut tier = Tier::load();
        let pilot = std::env::var_os("RWR_TIER_PILOT").is_some();
        if !pilot {
            assert!(
                std::env::var("RWR_TIER_ORDER").is_ok_and(|s| !s.is_empty()),
                "expected RWR_TIER_ORDER"
            );
        }
        // Keep only one style resident. A small main-only allocation must
        // not inherit the Classic projection and scatter capacities.
        for group in tier
            .trials
            .clone()
            .chunk_by(|a, b| a.style == b.style && a.fused == b.fused && a.batch == b.batch)
        {
            tier.style = group[0].style;
            let mut runner = Runner::new(&tier, pipes, group[0]);
            if let Ok(mode) = std::env::var("RWR_TIER_BINS") {
                runner.configure_bins(pipes, selector::Mode::parse(&mode));
            }
            for &trial in group {
                eprintln!("trial,{}", trial.label);
                runner.run(app, pipes, &tier, trial, pilot);
            }
        }
    });
}
