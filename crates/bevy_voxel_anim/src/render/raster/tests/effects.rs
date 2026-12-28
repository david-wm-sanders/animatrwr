//! The two Standard producers share the contour shader and camera presentation.
use crate::render::test_support::shader::{CONTOURS, ULTRA_CONTOURS, kernel_bindings, validate};

const CAMERA: &str = include_str!("../../../shaders/raster/camera.wesl");

#[test]
fn standard_contour_variants_match_the_viewer() {
    for (flags, bindings) in [
        ("RINGS,VIEW_BATCH,HARDWARE", &[0, 1, 2, 3, 4, 5, 6][..]),
        (ULTRA_CONTOURS, &[0, 1, 3, 4, 5, 6, 16, 17][..]),
    ] {
        let module = validate(CONTOURS, Some(flags)).unwrap();
        assert_eq!(kernel_bindings(&module, "contours"), bindings, "{flags}");
        // Both hosts supply five words per paint and two per saved sample.
        assert_eq!(array_stride(&module, 3), 20);
        assert_eq!(array_stride(&module, 5), 8);
    }
}

fn array_stride(module: &naga::Module, binding: u32) -> u32 {
    let (_, buffer) = module
        .global_variables
        .iter()
        .find(|(_, var)| {
            var.binding
                .as_ref()
                .is_some_and(|b| b.group == 0 && b.binding == binding)
        })
        .unwrap();
    let naga::TypeInner::Array { stride, .. } = module.types[buffer.ty].inner else {
        panic!("expected storage array at binding {binding}");
    };
    stride
}

#[test]
fn only_fading_surfaces_read_the_opacity_uniform() {
    for (flags, expected) in [(None, &[0, 3][..]), (Some("FADE"), &[0, 3, 4][..])] {
        let module = validate(CAMERA, flags).unwrap();
        assert_eq!(kernel_bindings(&module, "triangle"), []);
        assert_eq!(kernel_bindings(&module, "snapshot"), [0, 1, 2]);
        assert_eq!(kernel_bindings(&module, "surface"), expected);
        assert_eq!(array_stride(&module, 3), 8);
    }
}

// Plan 25's dense controls still compare against the original outline and
// projection kernels. Keep their contracts distinct from the viewer's.
mod trial {
    use super::{kernel_bindings, validate};
    use crate::render::test_support::shader::trial::{EFFECTS, contour_shader};

    #[test]
    fn contour_interface_parses() {
        let module = naga::front::wgsl::parse_str(&contour_shader()).unwrap();
        assert_eq!(kernel_bindings(&module, "contour_view"), [0, 1, 2, 3]);
    }

    #[test]
    fn effect_bindings_validate() {
        let staged = validate(EFFECTS, None).unwrap();
        let fused = validate(EFFECTS, Some("FUSED")).unwrap();
        assert_eq!(kernel_bindings(&staged, "collect"), [0, 1, 5, 6, 7]);
        let active = validate(EFFECTS, Some("FUSED,POINT_EFFECTS")).unwrap();
        assert_eq!(kernel_bindings(&fused, "project_fused"), [0, 2, 3, 14]);
        assert_eq!(kernel_bindings(&active, "project_fused"), [0, 2, 3, 14, 15]);
        assert_eq!(kernel_bindings(&fused, "collect_projected"), [5, 6, 7]);
        assert_eq!(kernel_bindings(&active, "collect_projected"), [5, 6, 7]);
        assert_eq!(kernel_bindings(&fused, "collect"), [0, 2, 5, 6, 7, 14]);
        assert_eq!(kernel_bindings(&staged, "pack_surface"), [0, 5, 16]);
        assert_eq!(kernel_bindings(&staged, "unpack_surface"), [0, 1, 3, 7, 16]);
        assert_eq!(kernel_bindings(&fused, "unpack_surface"), [0, 3, 7, 16]);
        // A uniform or capsule fade must not depend on centres or matrices.
        assert_eq!(kernel_bindings(&staged, "collect_static"), [0, 2, 5, 7]);
    }
}
