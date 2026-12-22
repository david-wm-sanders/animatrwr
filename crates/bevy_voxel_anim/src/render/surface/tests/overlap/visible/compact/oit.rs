//! Plan 37 5C.2. Validate the mixed shader without installing a renderer,
//! allocating buffers or changing the independent Stage 4 reference.
use bevy_msaa_oit::experimental::ResolveShader;

pub(in super::super) fn input() -> String {
    super::decoder() + "\n" + include_str!("oit.wgsl")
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
            assert_eq!(stride as usize, size_of::<super::DepthOwner>());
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
