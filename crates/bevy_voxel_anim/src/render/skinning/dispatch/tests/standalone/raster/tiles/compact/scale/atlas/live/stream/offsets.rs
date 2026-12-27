//! Plan 38, 4E. Prebuild the scatter and shading bindings together. Only
//! the pilot reads the block bases back. All paths share the page buffers.
use super::*;

type Pass = (ComputePipeline, BindGroup);

const DIRECT: &str = "MAIN_ONLY,LOCAL_OFFSETS";
const GROUP: &str = "MAIN_ONLY,GROUPED_COUNT,ROUNDS_2,GROUPED_SCATTER,LOCAL_OFFSETS";
const PACK: &str = "PACKED,LOCAL_OFFSETS";
const EMPTY_ABS: &str = "PACKED,SKIP_EMPTY";
const EMPTY_REL: &str = "PACKED,LOCAL_OFFSETS,SKIP_EMPTY";

// The adaptive trial swaps just the packed kernel and its bindings.
// All choices share the same scatter, headers, winners and contours.
pub(crate) struct PackedShade(Pass);

impl PackedShade {
    /// Use the scene depth test with the addressing chosen by the bin scan.
    /// The portable scan writes absolute headers and needs no block bases.
    pub(crate) fn select_scene(
        gpu: &RenderResources,
        live: &mut Live,
        records: &Buffer,
        single: bool,
    ) {
        let p = &live.page;
        let flags = match (p.local_offsets, single) {
            (true, true) => "PACKED,LOCAL_OFFSETS,EARLY_SCENE,CENTRE_ONLY",
            (true, false) => "PACKED,LOCAL_OFFSETS,EARLY_SCENE",
            (false, true) => "PACKED,EARLY_SCENE,CENTRE_ONLY",
            (false, false) => "PACKED,EARLY_SCENE",
        };
        let packed = kernel(gpu, DISTRIBUTE, "shade_candidates", Some(flags));
        let bases = p.local_offsets.then_some(&p.sums);
        Self::with_bases(gpu, p, records, &p.ids, packed, bases, None).install(live);
    }

    pub(crate) fn new(
        gpu: &RenderResources,
        live: &Live,
        records: &Buffer,
        shape: RasterTiles,
        flags: Option<&Buffer>,
    ) -> Self {
        Self::with_ids(gpu, live, records, shape, flags, &live.page.ids)
    }

    pub(in super::super) fn with_ids(
        gpu: &RenderResources,
        live: &Live,
        records: &Buffer,
        shape: RasterTiles,
        flags: Option<&Buffer>,
        ids: &Buffer,
    ) -> Self {
        assert_eq!(shape.bins(), live.page.layout.raster);
        let extra = match shape {
            RasterTiles::ByWidth | RasterTiles::AuditReject => Some(flags.unwrap()),
            _ => None,
        };
        Self::compile(
            gpu,
            live,
            records,
            ids,
            shape.entry(),
            &shape.flags(PACK),
            extra,
        )
    }

    pub(in super::super) fn compile(
        gpu: &RenderResources,
        live: &Live,
        records: &Buffer,
        ids: &Buffer,
        entry: &str,
        features: &str,
        extra: Option<&Buffer>,
    ) -> Self {
        let packed = kernel(gpu, DISTRIBUTE, entry, Some(features));
        Self::with_bases(
            gpu,
            &live.page,
            records,
            ids,
            packed,
            Some(&live.page.sums),
            extra,
        )
    }

    fn with_bases(
        gpu: &RenderResources,
        p: &Page,
        records: &Buffer,
        ids: &Buffer,
        packed: ComputePipeline,
        bases: Option<&Buffer>,
        extra: Option<&Buffer>,
    ) -> Self {
        let mut inputs = vec![
            (0, &p.view),
            (3, records),
            (5, &p.headers),
            (8, ids),
            (9, &p.winners),
            (11, &p.status),
            (16, &p.directory),
            (17, &p.depth),
        ];
        if let Some(buffer) = bases {
            inputs.push((6, buffer));
        }
        if let Some(buffer) = extra {
            inputs.push((18, buffer));
        }
        let group = bind(gpu, &packed, &inputs);
        Self((packed, group))
    }

    pub(crate) fn select(&self, live: &mut Live) {
        assert!(live.page.local_offsets);
        self.install(live);
    }

    fn install(&self, live: &mut Live) {
        let (kernel, group) = &self.0;
        live.kernels.packed = Some(kernel.clone());
        live.page.packed = Some(group.clone());
    }
}

pub(crate) struct OffsetVariants {
    scatter: [ScatterVariants; 3],
    shade: [Pass; 2],
}

impl OffsetVariants {
    pub(crate) fn new(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        Self::for_tiles(gpu, live, records, live.page.layout.raster)
    }

    pub(crate) fn for_tiles(
        gpu: &RenderResources,
        live: &Live,
        records: &Buffer,
        shape: RasterTiles,
    ) -> Self {
        let p = &live.page;
        assert_eq!(shape.bins(), p.layout.raster);
        assert!(matches!(
            p.layout.style,
            Style::Standard | Style::StandardReject | Style::StandardCompact
        ));
        let mut bins = counter_inputs(records, &p.cursors, &p.status, &p.directory).to_vec();
        bins.extend([(5, &p.headers), (6, &p.sums), (8, &p.ids)]);
        let scatter = |entry, flags: &str| {
            let pipeline = kernel(gpu, ATLAS, entry, Some(&live.raster_flags(flags)));
            let bindings = bind(gpu, &pipeline, &bins);
            (pipeline, bindings)
        };
        let direct = scatter("fill_actor_tiles", DIRECT);
        let grouped = scatter("bin_grouped_tiles", GROUP);
        let leader = scatter("bin_grouped_tiles", &format!("{GROUP},LEADER_BASE"));
        let packed = PackedShade::new(gpu, live, records, shape, None);
        Self {
            scatter: [
                ScatterVariants::for_fusion(gpu, live, records),
                ScatterVariants([direct.clone(), grouped]),
                ScatterVariants([direct, leader]),
            ],
            shade: [
                (
                    live.kernels.packed.clone().unwrap(),
                    p.packed.clone().unwrap(),
                ),
                packed.0,
            ],
        }
    }

    pub(crate) fn select(&self, live: &mut Live, path: usize) -> ScatterVariants {
        let relative = path != 0;
        let (kernel, group) = self.shade[usize::from(relative)].clone();
        live.kernels.packed = Some(kernel);
        live.page.packed = Some(group);
        live.page.local_offsets = relative;
        self.scatter[path].clone()
    }
}

// 8D review. Pair each addressing strategy with a shading-only control.
// Never change scatter, the scan or the candidate order within a pair.
pub(crate) struct BaseReads {
    offsets: OffsetVariants,
    absolute_control: PackedShade,
    relative_control: PackedShade,
}

impl BaseReads {
    pub(crate) fn new(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        let p = &live.page;
        assert_eq!(p.layout.raster, RasterTiles::Eight);
        let offsets = OffsetVariants::new(gpu, live, records);
        // Same relative pipeline, but the header already contains the
        // absolute address. A separate zero table makes the add a no-op.
        let bytes = p.sums.size();
        eprintln!("zero_base_bytes,{bytes}");
        let zeros = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Absolute header control"),
            contents: &vec![0; usize::try_from(bytes).unwrap()],
            usage: BufferUsages::STORAGE,
        });
        let zero = PackedShade::with_bases(
            gpu,
            p,
            records,
            &p.ids,
            offsets.shade[1].0.clone(),
            Some(&zeros),
            None,
        );
        let broadcast = PackedShade::compile(
            gpu,
            live,
            records,
            &p.ids,
            "shade_candidates",
            "PACKED,LOCAL_OFFSETS,BROADCAST_BASE",
            None,
        );
        Self {
            offsets,
            absolute_control: zero,
            relative_control: broadcast,
        }
    }

    // Check both layouts so a cheaper loop exit can be distinguished
    // from the saving specific to the relative block-base lookup.
    pub(crate) fn skip_empty(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        let p = &live.page;
        assert_eq!(p.layout.raster, RasterTiles::Eight);
        let shade = |flags, bases| {
            let kernel = kernel(gpu, DISTRIBUTE, "shade_candidates", Some(flags));
            PackedShade::with_bases(gpu, p, records, &p.ids, kernel, bases, None)
        };
        Self {
            offsets: OffsetVariants::new(gpu, live, records),
            absolute_control: shade(EMPTY_ABS, None),
            relative_control: shade(EMPTY_REL, Some(&p.sums)),
        }
    }

    pub(crate) fn select(&self, live: &mut Live, path: usize) -> ScatterVariants {
        let passes = self.offsets.select(live, usize::from(path >= 2));
        match path {
            0 | 2 => (),
            1 => self.absolute_control.install(live),
            3 => self.relative_control.select(live),
            _ => unreachable!(),
        }
        passes
    }
}

#[test]
fn local_offsets_bind_block_bases_in_each_consumer() {
    for (entry, flags) in [
        ("fill_actor_tiles", DIRECT),
        ("bin_grouped_tiles", GROUP),
        ("bin_grouped_tiles", &format!("{GROUP},LEADER_BASE")),
    ] {
        let module = validate(ATLAS, Some(flags)).unwrap();
        assert_eq!(kernel_bindings(&module, entry), [3, 4, 5, 6, 7, 8, 16]);
    }
    let absolute = validate(DISTRIBUTE, Some(EMPTY_ABS)).unwrap();
    assert_eq!(
        kernel_bindings(&absolute, "shade_candidates"),
        [0, 3, 5, 8, 9, 11, 16, 17]
    );
    for flags in [PACK, EMPTY_REL, "PACKED,LOCAL_OFFSETS,BROADCAST_BASE"] {
        let module = validate(DISTRIBUTE, Some(flags)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "shade_candidates"),
            [0, 3, 5, 6, 8, 9, 11, 16, 17]
        );
    }
}

#[test]
fn local_quadrants_keep_parent_bins_and_bindings() {
    for shape in [
        RasterTiles::Reject,
        RasterTiles::AuditReject,
        RasterTiles::Local,
        RasterTiles::Reuse,
        RasterTiles::ByWidth,
        RasterTiles::ByLength,
    ] {
        assert_eq!(shape.bins(), RasterTiles::Eight);
        let module = validate(DISTRIBUTE, Some(&shape.flags(PACK))).unwrap();
        let mut bindings = vec![0, 3, 5, 6, 8, 9, 11, 16, 17];
        if matches!(shape, RasterTiles::ByWidth | RasterTiles::AuditReject) {
            bindings.push(18);
        }
        assert_eq!(kernel_bindings(&module, shape.entry()), bindings);
        let entry = module
            .entry_points
            .iter()
            .find(|p| p.name == shape.entry())
            .unwrap();
        assert_eq!(entry.workgroup_size, [8, 8, 1]);
    }
}

#[test]
fn quadrant_shader_keeps_bindings_and_shrinks_winners() {
    for shape in [RasterTiles::Four, RasterTiles::FourShort] {
        let module = validate(DISTRIBUTE, Some(&shape.flags(PACK))).unwrap();
        assert_eq!(
            kernel_bindings(&module, "shade_quadrant"),
            [0, 3, 5, 6, 8, 9, 11, 16, 17]
        );
        let entry = module
            .entry_points
            .iter()
            .find(|p| p.name == "shade_quadrant")
            .unwrap();
        let width = if shape == RasterTiles::FourShort {
            32
        } else {
            64
        };
        assert_eq!(entry.workgroup_size, [width, 1, 1]);
        for (name, flags) in [("fill_actor_tiles", DIRECT), ("bin_grouped_tiles", GROUP)] {
            let scatter = validate(ATLAS, Some(&shape.flags(flags))).unwrap();
            assert_eq!(kernel_bindings(&scatter, name), [3, 4, 5, 6, 7, 8, 16]);
        }
    }
}
