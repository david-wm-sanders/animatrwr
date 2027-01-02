#[cfg(test)]
mod tests {
    use super::super::registry::{Extended, Registry, Vanilla};
    use super::*;
    use crate::render::test_support::{
        scale::shaders::DISTRIBUTE,
        shader::{kernel_bindings, validate},
    };

    #[test]
    #[ignore = "supervised layout specialisation on one device"]
    fn shared_stages() {
        crate::render::test_support::supervised_device(
            |app, _| {
                app.add_plugins(crate::VoxelAnimPlugin);
            },
            |app| {
                let world = app.sub_app(bevy::render::RenderApp).world();
                let registry = world.resource::<Registry>();
                let mut shared = SharedStages::default();
                let queue = |id, stages: &mut SharedStages| {
                    Pipelines::queue_source(
                        world.resource::<PipelineCache>(),
                        world.resource::<AssetServer>(),
                        true,
                        false,
                        REGIONAL_64,
                        registry.descriptor(id),
                        stages,
                    )
                };
                let start = std::time::Instant::now();
                let a = queue(registry.get::<Vanilla>().unwrap().id(), &mut shared);
                let count = shared.compute.len();
                let b = queue(registry.get::<Extended>().unwrap().id(), &mut shared);
                assert_eq!(shared.compute.len(), count + 1);
                assert_eq!(a.present, b.present);
                assert_eq!(a.fade, b.fade);
                assert_eq!(a.stages.len(), b.stages.len());
                for (left, right) in a.stages.iter().zip(&b.stages) {
                    let skin = left.bindings.iter().any(|entry| entry.1 == Poses);
                    assert_eq!(left.id != right.id, skin);
                }
                #[cfg(feature = "static-cloud")]
                {
                    let id = registry
                        .get::<super::super::registry::StaticCloud>()
                        .unwrap()
                        .id();
                    let fixed = queue(id, &mut shared);
                    assert_eq!(shared.compute.len(), count + 2);
                    assert_eq!(fixed.stages.len() + 1, a.stages.len());
                }
                eprintln!(
                    "shared kernels: {count} initial, {} total",
                    shared.compute.len()
                );
                crate::render::test_support::update_until(app, |app| {
                    let cache = app
                        .sub_app(bevy::render::RenderApp)
                        .world()
                        .resource::<PipelineCache>();
                    shared
                        .compute
                        .values()
                        .all(|id| cache.get_compute_pipeline(*id).is_some())
                        && cache.get_render_pipeline(a.present).is_some()
                        && cache.get_render_pipeline(a.fade).is_some()
                });
                eprintln!("all pipelines ready in {:?}", start.elapsed());
            },
        );
    }

    const STATIC_ENTRY: &str = include_str!(
        "../../../../../bevy_animated_pointclouds/src/shaders/raster/project_static.wesl"
    );

    #[test]
    fn static_projection_requires_only_its_own_decoder() {
        use crate::render::test_support::shader::{POSITION_COLOUR, compile_modules};
        let project =
            |decoder| compile_modules(STATIC_ENTRY, Some("DRAW_TABLE"), None, None, decoder);
        assert!(project(None).unwrap_err().contains("position_colour"));
        project(Some(POSITION_COLOUR)).unwrap();
    }

    #[test]
    fn layout_bindings_and_array_strides_match_the_selected_entry() {
        use crate::render::test_support::shader::SKIN_CENTRES;
        let stride = |module: &naga::Module, slot| {
            let (_, var) = module
                .global_variables
                .iter()
                .find(|(_, var)| var.binding.as_ref().is_some_and(|b| b.binding == slot))
                .unwrap();
            let naga::TypeInner::Array { stride, base, .. } = module.types[var.ty].inner else {
                panic!("expected array")
            };
            let mut layouter = naga::proc::Layouter::default();
            layouter.update(module.to_ctx()).unwrap();
            // Pages are bound at byte zero. Record offsets advance in whole
            // strides, including after an allocation is released and reused.
            let element = layouter[base];
            assert!(element.alignment.is_aligned(stride));
            assert_eq!(element.to_stride(), stride);
            stride
        };
        let host = |entries: &[Entry]| {
            let mut slots: Vec<_> = entries.iter().map(|entry| entry.0).collect();
            slots.sort_unstable();
            slots
        };
        for (source, flags, bindings, bytes) in [
            (STATIC_ENTRY, "DRAW_TABLE", STATIC_PROJECT, 16),
            (
                include_str!(
                    "../../../../../bevy_animated_pointclouds/src/shaders/raster/compact.wesl"
                ),
                "DRAW_TABLE,POINT_RANGES,VIEW_BATCH",
                PROJECT,
                8,
            ),
        ] {
            for defs in [flags.to_owned(), format!("{flags},POINT_EFFECTS")] {
                let module = validate(source, Some(&defs)).unwrap();
                assert_eq!(kernel_bindings(&module, "project"), host(bindings));
                assert_eq!(stride(&module, 2), bytes);
            }
        }
        let wrong = STATIC_ENTRY.replace("@binding(2)", "@binding(12)");
        let module = validate(&wrong, Some("DRAW_TABLE")).unwrap();
        assert_ne!(kernel_bindings(&module, "project"), host(STATIC_PROJECT));
        for (flags, matrices) in [("VIEW_BATCH", 17), ("VIEW_BATCH,MATRIX32", 32)] {
            let module = validate(SKIN_CENTRES, Some(flags)).unwrap();
            assert_eq!(kernel_bindings(&module, "skin_centres"), [0, 1, 2, 3]);
            assert_eq!(stride(&module, 0), 8);
            assert_eq!(stride(&module, 1), 64 * matrices);
        }
    }

    #[test]
    fn shade_bindings_match_fixed_and_recovery_shaders() {
        for routing in [REGIONAL_64, &[]] {
            for adaptive in [false, true] {
                let flags = [shade_flags(adaptive), routing].concat().join(",");
                let module = validate(DISTRIBUTE, Some(&flags)).unwrap();
                let mut host: Vec<_> = shade_bindings(adaptive, routing)
                    .iter()
                    .map(|entry| entry.0)
                    .collect();
                host.sort_unstable();
                assert_eq!(
                    kernel_bindings(&module, "shade_candidates"),
                    host,
                    "{flags}"
                );
            }
        }
    }
}
