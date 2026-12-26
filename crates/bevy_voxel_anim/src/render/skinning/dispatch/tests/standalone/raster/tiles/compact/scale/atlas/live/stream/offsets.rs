//! Plan 38, 4E. Prebuild the scatter and shading bindings together. Only
//! the pilot reads the block bases back. All paths share the page buffers.
use super::*;

type Pass = (ComputePipeline, BindGroup);

const DIRECT: &str = "MAIN_ONLY,LOCAL_OFFSETS";
const GROUP: &str = "MAIN_ONLY,GROUPED_COUNT,ROUNDS_2,GROUPED_SCATTER,LOCAL_OFFSETS";
const PACK: &str = "PACKED,LOCAL_OFFSETS";

pub(crate) struct OffsetVariants {
    scatter: [ScatterVariants; 3],
    shade: [Pass; 2],
}

impl OffsetVariants {
    pub(crate) fn new(gpu: &RenderResources, live: &Live, records: &Buffer) -> Self {
        let p = &live.page;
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
        let entry = if p.layout.raster == RasterTiles::Eight {
            "shade_candidates"
        } else {
            "shade_quadrant"
        };
        let packed = kernel(gpu, DISTRIBUTE, entry, Some(&live.raster_flags(PACK)));
        let group = bind(
            gpu,
            &packed,
            &[
                (0, &p.view),
                (3, records),
                (5, &p.headers),
                (6, &p.sums),
                (8, &p.ids),
                (9, &p.winners),
                (11, &p.status),
                (16, &p.directory),
                (17, &p.depth),
            ],
        );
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
                (packed, group),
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
    let module = validate(DISTRIBUTE, Some(PACK)).unwrap();
    assert_eq!(
        kernel_bindings(&module, "shade_candidates"),
        [0, 3, 5, 6, 8, 9, 11, 16, 17]
    );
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
