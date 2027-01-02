//! Validate the same shader combinations used by the hardware trials.
use super::{DepthOwner, WinnerFormat};
use bevy_msaa_oit::experimental::ResolveShader;

// These historical WGSL trials append their own bindings and entry points.
// Include the complete, binding-free colour module without parsing shader text.
fn decoder() -> String {
    concat!(
        include_str!("../../../../../../bevy_animated_pointclouds/src/shaders/common/colour.wesl"),
        "\n",
        include_str!("../overlap/visible/compact/decode.wgsl")
    )
    .to_owned()
}

pub fn shader_source() -> String {
    decoder()
        + "\n"
        + include_str!("../overlap/visible.wgsl")
        + "\n"
        + include_str!("../overlap/visible/compact_order.wgsl")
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

pub fn input() -> String {
    decoder() + "\n" + include_str!("../overlap/visible/compact/oit.wgsl")
}

#[test]
fn mixed_resolve_reads_native_records_only_in_compute() {
    let source = ResolveShader::Mixed(&input()).source();
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::MULTISAMPLED_SHADING
            | naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
    )
    .validate(&module)
    .unwrap();

    let mut bindings = Vec::new();
    for (handle, var) in module.global_variables.iter() {
        let Some(binding) = &var.binding else {
            continue;
        };
        for (index, entry) in module.entry_points.iter().enumerate() {
            if info.get_entry_point(index)[handle].is_empty() {
                continue;
            }
            if binding.group == 1 {
                assert_eq!(entry.name, "resolve");
                assert_eq!(
                    var.space,
                    naga::AddressSpace::Storage {
                        access: naga::StorageAccess::LOAD
                    }
                );
            }
            if entry.name == "resolve" {
                bindings.push((binding.group, binding.binding, var.name.as_deref().unwrap()));
            }
        }
        if var.name.as_deref() == Some("ordered_input") {
            let naga::TypeInner::Array { stride, .. } = module.types[var.ty].inner else {
                panic!("expected compact winner array");
            };
            assert_eq!(stride, 8);
            assert_eq!(stride as usize, size_of::<DepthOwner>());
        }
    }
    bindings.sort_unstable();
    assert_eq!(
        bindings,
        [
            (0, 1, "opaque"),
            (0, 2, "tile"),
            (0, 3, "pool"),
            (0, 4, "output"),
            (1, 2, "points"),
            (1, 3, "centres"),
            (1, 9, "jobs"),
            (1, 11, "slots"),
            (1, 13, "ordered_input"),
        ]
    );
}
