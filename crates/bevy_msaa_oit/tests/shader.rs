use bevy_msaa_oit::experimental::ResolveShader;
use std::borrow::Cow;

#[test]
fn mesh_only_shader_is_valid() {
    let source = ResolveShader::MeshOnly.source();
    assert!(matches!(source, Cow::Borrowed(_)));
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::MULTISAMPLED_SHADING
            | naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32,
    )
    .validate(&module)
    .unwrap();
    assert_eq!(module.entry_points.len(), 5);
    let index = module
        .entry_points
        .iter()
        .position(|p| p.name == "resolve")
        .unwrap();
    let resolve = info.get_entry_point(index);
    let mut bindings = Vec::new();
    for (handle, var) in module.global_variables.iter() {
        if let Some(binding) = &var.binding {
            assert_eq!(binding.group, 0);
            if !resolve[handle].is_empty() {
                bindings.push(binding.binding);
            }
        }
    }
    bindings.sort_unstable();
    assert_eq!(bindings, [1, 2, 3, 4]);
}
