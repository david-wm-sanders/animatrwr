//! Plan 25, 8D.5. Reuse one scratch list across all three controls.
pub(crate) mod cooperation;
use super::*;
use stream::offsets::PackedShade;

const SOURCE: &str = include_str!("ordering.wesl");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Original,
    Copy,
    Near,
    Bounds,
}

#[derive(Clone)]
pub(in super::super) struct OrderingPass {
    kernel: ComputePipeline,
    group: BindGroup,
    pub(super) output: Buffer,
    pub(super) order: Order,
}

impl OrderingPass {
    pub(in super::super) fn encode(&self, e: &mut wgpu::CommandEncoder, page: &Page) {
        let tiles = u32::try_from(page.headers.size() / 8).unwrap();
        dispatch(e, &self.kernel, &self.group, UVec3::new(tiles, 1, 1));
    }
}

pub(crate) struct Variant {
    pub(crate) order: Order,
    pass: Option<OrderingPass>,
    shade: PackedShade,
    audit: Option<(PackedShade, Buffer)>,
}

fn ordering_pass(
    gpu: &RenderResources,
    p: &Page,
    records: &Buffer,
    output: &Buffer,
    order: Order,
) -> Option<OrderingPass> {
    let entry = match order {
        Order::Original => None,
        Order::Copy => Some("copy_list"),
        Order::Near => Some("near_first"),
        Order::Bounds => Some("batch_bounds"),
    };
    entry.map(|name| {
        let kernel = kernel(gpu, SOURCE, name, Some("LOCAL_OFFSETS"));
        let mut inputs = vec![
            (5, &p.headers),
            (6, &p.sums),
            (8, &p.ids),
            (11, &p.status),
            (18, output),
        ];
        if order != Order::Copy {
            inputs.push((3, records));
        }
        let group = bind(gpu, &kernel, &inputs);
        OrderingPass {
            kernel,
            group,
            output: output.clone(),
            order,
        }
    })
}

impl Variant {
    pub(crate) fn build(
        gpu: &RenderResources,
        live: &Live,
        records: &Buffer,
        output: &Buffer,
        counters: Option<&Buffer>,
    ) -> [Self; 4] {
        let p = &live.page;
        assert!(p.local_offsets);
        assert_eq!(p.ids.size(), output.size());
        assert!(
            p.headers.size() / 8 <= u64::from(gpu.0.limits().max_compute_workgroups_per_dimension)
        );
        // 8D.6a crosses the two list orders with and without rejection.
        // The counter binding exists only in pilot pipelines.
        let paths = if counters.is_some() {
            [Order::Original, Order::Original, Order::Near, Order::Near]
        } else {
            [Order::Original, Order::Copy, Order::Near, Order::Bounds]
        };
        std::array::from_fn(|index| {
            let order = paths[index];
            let pass = ordering_pass(gpu, p, records, output, order);
            let ids = if matches!(order, Order::Near | Order::Copy) {
                output
            } else {
                &p.ids
            };
            let stats = counters.filter(|_| index % 2 == 1);
            let raster = if stats.is_some() {
                RasterTiles::Reject
            } else {
                RasterTiles::Eight
            };
            let shade = PackedShade::with_ids(gpu, live, records, raster, None, ids);
            let audit = stats.map(|buffer| {
                let shader = PackedShade::with_ids(
                    gpu,
                    live,
                    records,
                    RasterTiles::AuditReject,
                    Some(buffer),
                    ids,
                );
                (shader, buffer.clone())
            });
            Self {
                order,
                pass,
                shade,
                audit,
            }
        })
    }

    pub(crate) fn select(&self, live: &mut Live, pilot: bool) {
        live.page.ordering.clone_from(&self.pass);
        live.page.rejection_stats = None;
        if pilot && let Some((shader, counters)) = &self.audit {
            live.page.rejection_stats = Some(counters.clone());
            shader.select(live);
        } else {
            self.shade.select(live);
        }
    }
}

impl Live {
    pub(crate) fn list_bytes(&self) -> u64 {
        self.page.ids.size()
    }
}

#[test]
fn order_kernels_only_bind_inputs_they_use() {
    let module = validate(SOURCE, Some("LOCAL_OFFSETS")).unwrap();
    assert_eq!(kernel_bindings(&module, "copy_list"), [5, 6, 8, 11, 18]);
    for entry in ["batch_bounds", "near_first"] {
        assert_eq!(kernel_bindings(&module, entry), [3, 5, 6, 8, 11, 18]);
    }
}
