use rwr_data::{
    AnimationSet, Error, Model,
    xml::{AnimationsXml, ModelXml},
};
use std::error::Error as _;

const STICK: &str = r#"<stick a="42" b="7"/>"#;
const MODEL: &str = r#"<model>
  <voxels>
    <voxel x="-2" y="0" z="1" r="1" g="0" b="0"/>
    <voxel x="3" y="0" z="0" r="0" g="1" b="0" a="0.5"/>
  </voxels>
  <skeletonVoxelBindings>
    <group constraintIndex="1"><voxel index="0"/></group>
    <group constraintIndex="0"><voxel index="0"/></group>
  </skeletonVoxelBindings>
  <skeleton>
    <particle id="7" x="1" y="0" z="0"/>
    <particle id="42" x="0" y="1" z="0"/>
    <stick a="7" b="42"/>
    <stick a="42" b="7"/>
  </skeleton>
</model>"#;

#[test]
fn particle_metadata_survives_both_validation_paths() {
    let text = MODEL
        .replace(
            "id=\"7\"",
            r#"id="7" invMass="0" name="A &amp; B" bodyAreaHint="0" extra="ok""#,
        )
        .replace("id=\"42\"", r#"id="42" name="""#);
    let raw = ModelXml::from_xml(&text).unwrap();
    let particles = &raw.skeleton.particles;
    assert_eq!(particles[0].inv_mass, Some(0.0));
    assert_eq!(particles[0].name.as_deref(), Some("A & B"));
    assert_eq!(particles[0].body_area_hint, Some(0));
    assert_eq!(particles[1].name.as_deref(), Some(""));
    assert_eq!(particles[1].inv_mass, None);
    assert_eq!(particles[1].body_area_hint, None);
    let limited = ModelXml::from_xml(&text)
        .unwrap()
        .validate_constraints(17)
        .unwrap();
    assert_eq!(&limited.particles, particles);
    let strict = raw.validate().unwrap();
    assert_eq!(strict.particles, limited.particles);
    assert_eq!(strict.sticks, [(0, 1), (1, 0)]);
}

#[test]
fn root_errors_distinguish_wrong_and_unreadable_documents() {
    for (xml, found) in [(CLIPS, "animations"), ("", "no readable root")] {
        let error = Model::from_xml(xml).unwrap_err();
        assert!(matches!(
            error,
            Error::Root {
                expected: "model",
                ..
            }
        ));
        assert_eq!(
            error.to_string(),
            format!("Expected <model> root, found {found}")
        );
        assert!(error.source().is_none());
    }
}

#[test]
fn malformed_model_exposes_the_original_xml_error() {
    let xml = MODEL.replace("</model>", "</wrong>");
    let error = Model::from_xml(&xml).unwrap_err();
    assert!(matches!(error, Error::Xml(_)));
    let source = error.source().unwrap();
    assert!(source.is::<quick_xml::DeError>());
    assert_eq!(error.to_string(), source.to_string());
}

#[test]
fn invalid_numeric_particle_metadata_is_reported() {
    for attr in [
        r#"invMass="none""#,
        r#"bodyAreaHint="1.5""#,
        r#"invMass="""#,
        r#"bodyAreaHint="""#,
    ] {
        let text = MODEL.replace("id=\"7\"", &format!(r#"id="7" {attr}"#));
        assert!(
            matches!(Model::from_xml(&text), Err(Error::Xml(_))),
            "{attr}"
        );
    }
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The default and authored alpha values are exactly representable"
)]
fn resolves_sparse_ids_and_keeps_all_source_assignments() {
    let model = Model::from_xml(MODEL).unwrap();
    assert_eq!(model.particles[1].id, 42);
    assert_eq!(model.sticks, [(0, 1), (1, 0)]);
    assert_eq!(model.voxels[0].x, -2);
    assert_eq!(model.voxels[0].a, 1.0);
    assert_eq!(model.voxels[1].a, 0.5);
    assert_eq!(model.first_bindings, [Some(1), None]);
    assert_eq!(model.groups.len(), 2);
    assert_eq!(model.groups[1].voxel_refs[0].index, 0);
    assert_eq!(model.diagnostics.duplicate_bindings, 1);
    assert_eq!(model.diagnostics.unbound_voxels, 1);
}

#[test]
fn resolves_sticks_beyond_the_renderer_limit() {
    let text = MODEL
        .replace(STICK, &STICK.repeat(17))
        .replace("constraintIndex=\"1\"", "constraintIndex=\"17\"");
    let model = Model::from_xml(&text).unwrap();
    assert_eq!(model.sticks.len(), 18);
    assert_eq!(model.sticks[17], (1, 0));
    assert_eq!(model.first_bindings[0], Some(17));
    assert!(model.diagnostics.ignored_groups.is_empty());
}

#[test]
fn limited_validation_never_reassigns_an_ignored_first_binding() {
    let text = MODEL.replace("constraintIndex=\"1\"", "constraintIndex=\"17\"");
    assert!(matches!(
        Model::from_xml(&text),
        Err(Error::MissingStick {
            group: 0,
            stick: 17
        })
    ));
    let model = ModelXml::from_xml(&text)
        .unwrap()
        .validate_constraints(17)
        .unwrap();
    assert_eq!(model.first_bindings, [Some(17), None]);
    assert_eq!(model.diagnostics.ignored_groups, [0]);
    assert_eq!(model.diagnostics.duplicate_bindings, 1);
    let bad = text.replacen("index=\"0\"", "index=\"9\"", 1);
    let error = ModelXml::from_xml(&bad)
        .unwrap()
        .validate_constraints(17)
        .unwrap_err();
    assert!(matches!(
        error,
        Error::MissingVoxel {
            group: 0,
            stick: 17,
            voxel: 9
        }
    ));
    assert_eq!(
        error.to_string(),
        "Bone 17 references missing voxel 9 in group 0"
    );
    assert!(error.source().is_none());
}

#[test]
fn malformed_references_remain_inspectable_before_validation() {
    let text = MODEL.replace("b=\"42\"", "b=\"99\"");
    let raw = ModelXml::from_xml(&text).unwrap();
    assert_eq!(raw.skeleton.sticks[0].b, 99);
    assert!(matches!(
        raw.validate(),
        Err(Error::UnknownParticle { stick: 0, id: 99 })
    ));
    assert!(matches!(
        Model::from_xml(&MODEL.replace("id=\"42\"", "id=\"7\"")),
        Err(Error::DuplicateParticle { id: 7 })
    ));
}

const CLIPS: &str = r#"<animations>
  <animation comment="run" loop="1" end="2" speed="1.5">
    <frame time="1"><position x="1" y="0" z="0"/></frame>
    <frame time="0"><position x="2" y="0" z="0"/></frame>
    <frame time="0"><position x="3" y="0" z="0"/></frame>
  </animation>
  <animation comment="stop" loop="0" end="1">
    <frame time="0"><position x="4" y="0" z="0"/></frame>
  </animation>
</animations>"#;

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The fixture's frame times and speeds are exactly representable"
)]
fn sorts_frames_stably_and_indexes_clips_in_source_order() {
    let raw = AnimationsXml::from_xml(CLIPS).unwrap();
    assert_eq!(raw.animations[0].frames[0].time, 1.0);
    let set = raw.validate().unwrap();
    let frames = &set.clips[0].keyframes;
    assert_eq!(
        frames.iter().map(|f| f.positions[0][0]).collect::<Vec<_>>(),
        [2., 3., 1.]
    );
    for (index, name) in ["run", "stop"].iter().enumerate() {
        assert_eq!(set.name_to_index[*name], index);
        assert_eq!(set.name_to_index[&index.to_string()], index);
    }
    assert_eq!(set.clips[0].speed, 1.5);
    assert_eq!(set.clips[1].speed, 1.);
    assert_eq!(set.required_particles().unwrap(), 1);
    assert!(
        !set.compatible_with(&Model::from_xml(MODEL).unwrap())
            .unwrap()
    );
}

#[test]
fn checks_frame_sizes_across_clips() {
    let position = r#"<position x="4" y="0" z="0"/>"#;
    let text = CLIPS.replace(position, &position.repeat(2));
    let error = AnimationSet::from_xml(&text).unwrap_err();
    assert!(matches!(
        error,
        Error::ParticleCount {
            clip: 1,
            frame: 0,
            count: 2,
            expected: 1
        }
    ));
    assert_eq!(
        error.to_string(),
        "clip 1, frame 0 has 2 particles, expected 1"
    );
}

#[test]
fn rejects_non_finite_timing_with_source_indices() {
    for value in ["NaN", "inf", "-inf"] {
        for (field, original) in [("speed", "1.5"), ("end", "2")] {
            let bad = CLIPS.replace(
                &format!("{field}=\"{original}\""),
                &format!("{field}=\"{value}\""),
            );
            assert!(matches!(
                AnimationSet::from_xml(&bad),
                Err(Error::ClipTiming { clip: 0, .. })
            ));
        }
        let bad = CLIPS.replace("time=\"1\"", &format!("time=\"{value}\""));
        assert!(matches!(
            AnimationSet::from_xml(&bad),
            Err(Error::FrameTiming {
                clip: 0,
                frame: 0,
                ..
            })
        ));
    }
}
