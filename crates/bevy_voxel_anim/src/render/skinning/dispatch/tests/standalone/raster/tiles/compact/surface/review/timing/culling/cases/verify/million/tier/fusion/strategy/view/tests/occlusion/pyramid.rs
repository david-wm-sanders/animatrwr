//! Standalone controls for the 9.5 snapshot and hierarchy trials.
use super::*;

const SHADER: &str = include_str!("pyramid.wesl");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Reduction {
    #[default]
    Separate,
    Fused,
    Waves,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Variant {
    pub reduction: Reduction,
    conditional: bool,
}

impl Variant {
    pub(super) fn configured(key: &str) -> Option<Self> {
        let name = std::env::var(key).ok()?;
        let mode = name.strip_suffix("-auto");
        let reduction = match mode.unwrap_or(&name) {
            "separate" => Reduction::Separate,
            "fused" => Reduction::Fused,
            "waves" => Reduction::Waves,
            _ => panic!("unknown {key} variant {name}"),
        };
        Some(Self {
            reduction,
            conditional: mode.is_some(),
        })
    }

    pub(super) fn coarse(self, tests: &[[u32; 6]]) -> bool {
        !self.conditional || tests.iter().any(wide)
    }
}

// Mirror depth.wesl::hidden after all padding and clipping. Both
// zero-area sentinels and frustum-culled slots must be ignored.
fn wide(&[x, y, r, b, _, slot]: &[u32; 6]) -> bool {
    slot != u32::MAX && r > x && b > y && (r - x).max(b - y) > 64
}

fn flags(single: bool, waves: bool) -> Option<&'static str> {
    match (single, waves) {
        (false, false) => None,
        (true, false) => Some("SINGLE"),
        (false, true) => Some("WAVES"),
        (true, true) => Some("SINGLE,WAVES"),
    }
}

pub(super) struct Snapshots {
    portable: ComputePipeline,
    waves: Option<ComputePipeline>,
}

impl Snapshots {
    pub(super) fn new(gpu: &RenderResources, single: bool) -> Self {
        let build = |waves| kernel(gpu, SHADER, "snapshot_fine", flags(single, waves));
        Self {
            portable: build(false),
            waves: gpu
                .0
                .features()
                .contains(Features::SUBGROUP)
                .then(|| build(true)),
        }
    }

    pub(super) fn pipeline(&self, mode: Reduction) -> Option<&ComputePipeline> {
        match mode {
            Reduction::Separate => None,
            Reduction::Fused => Some(&self.portable),
            // Require an actual wave run when explicitly benchmarking B.
            Reduction::Waves => Some(
                self.waves
                    .as_ref()
                    .expect("wave trial requires subgroups, use fused for portable reduction"),
            ),
        }
    }
}

// Recompute both levels from the captured samples outside the clocks.
// A wrong cell may be invisible in the final image for this camera.
pub(super) fn verify(gpu: &RenderResources, pass: &Pass, samples: &[u32]) {
    let size = pass.tier.size;
    let check = |side: u32, buf: &Buffer| {
        let columns = size.x.div_ceil(side);
        let mut expected = vec![u32::MAX; (columns * size.y.div_ceil(side)) as usize];
        for (i, pixel) in samples.as_chunks::<4>().0.iter().enumerate() {
            let at = count(i);
            let cell = (at / size.x / side) * columns + (at % size.x / side);
            let z = &mut expected[cell as usize];
            *z = (*z).min(*pixel.iter().min().unwrap());
        }
        assert_eq!(words::<u32>(gpu, buf), expected, "{side} px minimum");
    };
    check(8, &pass.gates.fine);
    if pass.coarse {
        check(32, &pass.gates.coarse);
    }
}

#[test]
fn depth_cell_bindings() {
    for single in [false, true] {
        for waves in [false, true] {
            let m = validate(SHADER, flags(single, waves)).unwrap();
            assert_eq!(
                kernel_bindings(&m, "snapshot_fine"),
                if single { [0, 4, 5, 6] } else { [0, 3, 4, 6] }
            );
        }
    }
}

#[test]
fn coarse_level_uses_exclusive_padded_extents() {
    let mut queries = vec![[0; 6], [u32::MAX; 6], [12, 10, 76, 74, 1, 0]];
    let auto = Variant {
        conditional: true,
        ..default()
    };
    assert!(!auto.coarse(&queries));
    assert!(Variant::default().coarse(&queries));
    for wide in [[12, 10, 77, 74, 1, 1], [12, 10, 76, 75, 1, 1]] {
        queries.push(wide);
        assert!(auto.coarse(&queries));
        queries.pop();
    }
}
