//! 7A. Winner addresses are in samples. Only byte counts depend on the format.
use super::*;
pub(super) mod oit;
mod order;
pub(super) use order::{Kernels, fits as order_fits};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WinnerFormat {
    Shaded,
    DepthOwner,
}

impl WinnerFormat {
    pub(super) const fn stride(self) -> u64 {
        match self {
            Self::Shaded => size_of::<[u32; 4]>() as u64,
            Self::DepthOwner => size_of::<DepthOwner>() as u64,
        }
    }
}

// Same layout as WGSL DepthOwner. Zero is valid reverse Z. A negative depth
// marks an empty sample even if a previously used slot contained an owner.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct DepthOwner {
    pub depth: f32,
    pub owner: u32,
}

// The standalone WGSL trial has no WESL import resolver. Reuse the actual
// palette and flag from the billboard shader, including its default colour.
fn decoder() -> String {
    let shader = include_str!("../../../../../skinned_billboard.wesl");
    let flag = shader
        .lines()
        .find(|line| line.starts_with("const FLAG_BONE_COLOR:"))
        .unwrap();
    let start = shader.find("fn constraint_color(").unwrap();
    let (palette, _) = shader[start..].split_once("@vertex").unwrap();
    format!("{flag}\n{palette}\n{}", include_str!("compact/decode.wgsl"))
}

pub(super) fn shader_source() -> String {
    decoder() + "\n" + include_str!("../visible.wgsl") + "\n" + include_str!("compact_order.wgsl")
}

pub(super) fn supported(limits: &WgpuLimits) -> bool {
    // Points, centres, jobs, compact input, slots, shaded audit output.
    limits.max_storage_buffers_per_shader_stage >= 6 && limits.max_bindings_per_bind_group >= 14
}

impl Frame<'_> {
    // Freeze extraction across both passes. Rebuild jobs from original draw
    // indices and group by point page again, even after atlas reuse. A slot
    // or point offset alone cannot identify the correct pose or point buffer.
    pub(super) fn compact_audit(&self, encoder: &mut CommandEncoder, output: &Buffer) {
        assert_eq!(self.scratch.format, WinnerFormat::DepthOwner);
        let device = self.world.resource::<RenderDevice>();
        assert!(supported(&device.limits()));
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("7A winner decode"),
            source: ShaderSource::Wgsl(shader_source().into()),
        });
        let side = self.scratch.pool.as_ref().map_or(1, |p| p.side);
        let pipeline = |entry| {
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: PipelineCompilationOptions {
                    constants: &[("STORAGE_SIDE", f64::from(side))],
                    ..default()
                },
                cache: None,
            })
        };
        let gather = pipeline(if side == 1 {
            "gather_compact"
        } else {
            "gather_compact_tiles"
        });
        self.gather_with(encoder, &gather, Gather::Batched, None, None);
        let decode = pipeline("decode_compact");
        let indices = (0..self.layout.words.len()).collect::<Vec<_>>();
        self.dispatch_page(
            encoder,
            &decode,
            &decode.get_bind_group_layout(0).into(),
            gather::Operation::Decode(output),
            &indices,
            &mut GatherStats::default(),
        );
    }
}

#[test]
fn validate_control_and_compact_entry_points() {
    let source = shader_source();
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
    )
    .validate(&module)
    .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
    for (name, expected) in [
        ("gather_batch", &[0, 1, 2, 3, 5, 9][..]),
        ("gather_tiles", &[0, 1, 2, 3, 5, 9, 11]),
        ("gather_compact", &[0, 1, 9, 13]),
        ("gather_compact_tiles", &[0, 1, 9, 11, 13]),
        ("decode_compact", &[2, 3, 5, 9, 11, 13]),
        ("compose_compact", &[2, 3, 6, 8, 9, 10, 11, 13, 14]),
    ] {
        let index = module
            .entry_points
            .iter()
            .position(|entry| entry.name == name)
            .unwrap();
        let used = info.get_entry_point(index);
        let mut bindings = module
            .global_variables
            .iter()
            .filter(|(handle, _)| !used[*handle].is_empty())
            .filter_map(|(_, var)| Some(var.binding.as_ref()?.binding))
            .collect::<Vec<_>>();
        bindings.sort_unstable();
        assert_eq!(bindings, expected, "{name}");
    }
    for (name, expected) in [
        ("DepthOwner", WinnerFormat::DepthOwner),
        ("Winner", WinnerFormat::Shaded),
    ] {
        let ty = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(name))
            .unwrap()
            .1;
        let naga::TypeInner::Struct { span, ref members } = ty.inner else {
            panic!("expected winner struct")
        };
        assert_eq!(u64::from(span), expected.stride());
        assert_eq!(members[0].offset, 0);
        assert_eq!(members[1].offset, 4);
    }
}

// Independent CPU check of the readback contract. Each job supplies the
// point offset within its bound page and a separate posed-centre offset.
#[test]
fn owner_is_local_to_the_draw_even_at_reverse_z_zero() {
    let locate = |hit: DepthOwner, params: [u32; 8]| {
        if hit.depth < 0. {
            return None;
        }
        let item = hit.owner.checked_sub(1)?;
        let local = item >> 1;
        Some((
            params[0].checked_add(local)?,
            params[4].checked_add(local)?,
            item & 1,
        ))
    };
    let params = [12, 0, 0, 0, 80, 0, 0, 0];
    let raw = [0u32, 7, 0, 8, (-1f32).to_bits(), 7, 0, 0];
    let samples: &[DepthOwner] = bytemuck::cast_slice(&raw);
    assert_eq!(samples.len(), 4);
    assert_eq!(locate(samples[0], params), Some((15, 83, 0)));
    assert_eq!(locate(samples[1], params), Some((15, 83, 1)));
    assert_eq!(locate(samples[2], params), None);
    assert_eq!(locate(samples[3], params), None);
    let mut moved = params;
    moved[4] = 96;
    assert_eq!(locate(samples[0], moved), Some((15, 99, 0)));
    moved[0] = u32::MAX;
    assert_eq!(locate(samples[0], moved), None);
}
