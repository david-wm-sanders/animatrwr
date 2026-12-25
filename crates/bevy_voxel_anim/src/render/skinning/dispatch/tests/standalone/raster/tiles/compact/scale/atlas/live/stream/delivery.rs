//! Plan 38 7A. The first two controls transfer raw depth/owner records.
//! The other two write body colour without searching neighbouring depths.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pass {
    Standard,
    Copy,
    Store,
    Body,
    Staged,
}

impl Pass {
    pub(crate) fn raw(self) -> bool {
        matches!(self, Self::Copy | Self::Store)
    }
}

const FEATURES: [&str; 3] = ["RAW_STORE", "BODY_ONLY", "STAGED_BODY"];

pub(super) struct Controls([(ComputePipeline, BindGroup); 3]);

impl Controls {
    pub(super) fn new(
        gpu: &RenderResources,
        live: &Live,
        saved: &Buffer,
        points: &Buffer,
        jobs: &Buffer,
    ) -> Self {
        let page = &live.page;
        let filter = live.filter.as_ref().unwrap();
        assert!(matches!(
            page.layout.style,
            Style::Standard | Style::StandardReject
        ));
        Self(FEATURES.map(|name| {
            let mut inputs = vec![
                (0, &live.view),
                (3, &filter.paint),
                (4, &page.winners),
                (5, saved),
                (16, &page.directory),
            ];
            if name != "RAW_STORE" {
                inputs.extend([(1, jobs), (2, points)]);
            }
            let mut flags = name.to_owned();
            if page.layout.style.reject_empty() {
                flags.push_str(",REJECT_EMPTY");
                inputs.push((6, &page.headers));
            }
            let pipe = kernel(gpu, contours::SOURCE, "contours", Some(&flags));
            let group = bind(gpu, &pipe, &inputs);
            (pipe, group)
        }))
    }

    pub(super) fn draw(&self, e: &mut wgpu::CommandEncoder, stream: &Stream, offset: u64) {
        let page = &stream.live.page;
        let index = match stream.delivery {
            Pass::Standard => unreachable!(),
            Pass::Copy => {
                e.copy_buffer_to_buffer(
                    &page.winners,
                    0,
                    &stream.saved,
                    offset,
                    page.layout.winners,
                );
                return;
            }
            Pass::Store => 0,
            Pass::Body => 1,
            Pass::Staged => 2,
        };
        let (pipe, group) = &self.0[index];
        let dims = page.layout.shade;
        dispatch(
            e,
            pipe,
            group,
            UVec3::new(dims.x.div_ceil(2), dims.y.div_ceil(2), dims.z),
        );
    }
}

impl Stream {
    // After the delivery timestamp, regenerate Standard before resolve so
    // raw IDs are never read as RGBA. Only the delivery interval is valid
    // for Copy and Store. Check every saved byte in untimed pilots.
    pub(crate) fn restore_colour(
        &self,
        gpu: &RenderResources,
        e: &mut wgpu::CommandEncoder,
        end: u64,
        pilot: bool,
    ) {
        let page = &self.live.page;
        let offset = end - page.layout.winners;
        if pilot {
            use crate::point_pool::tests::read_range;
            let next = gpu.0.create_command_encoder(&default());
            gpu.1.submit([std::mem::replace(e, next).finish()]);
            let mut start = 0;
            while start < page.layout.winners {
                let bytes = (page.layout.winners - start).min(24 * MIB);
                assert!(
                    read_range(gpu, &page.winners, start, bytes)
                        == read_range(gpu, &self.saved, offset + start, bytes),
                    "raw delivery mismatch at {start}"
                );
                start += bytes;
            }
            eprintln!("raw_verified,{offset},{start}");
        }
        self.live
            .filter
            .as_ref()
            .unwrap()
            .draw(e, &page.layout, &self.saved, offset);
    }
}

#[test]
fn diagnostic_bindings_match_each_store_path() {
    for name in FEATURES {
        for reject in [false, true] {
            let flags = if reject {
                format!("{name},REJECT_EMPTY")
            } else {
                name.to_owned()
            };
            let module = validate(contours::SOURCE, Some(&flags)).unwrap();
            let mut expected = vec![0, 3, 4, 5, 16];
            if name != "RAW_STORE" {
                expected.extend([1, 2]);
            }
            if reject {
                expected.push(6);
            }
            expected.sort_unstable();
            assert_eq!(kernel_bindings(&module, "contours"), expected);
        }
    }
}
