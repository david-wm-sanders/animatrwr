use quick_xml::{Reader, Writer, events::Event};
use rwr_data::{Error, Model};

const FIXTURE: &str = include_str!("fixtures/shift.xml");

#[test]
fn original_indices_and_conflicting_assignments_are_available() {
    let model = Model::from_xml(FIXTURE).unwrap();
    let base = &model.particles[0];
    assert_eq!(base.id, 30);
    assert_eq!(base.name.as_deref(), Some("base"));
    assert_eq!(base.inv_mass, Some(1.0));
    assert_eq!(base.body_area_hint, Some(1));
    assert!(
        model.particles[1..]
            .iter()
            .all(|p| p.inv_mass.is_none() && p.name.is_none() && p.body_area_hint.is_none())
    );
    assert_eq!(model.sticks, [(0, 1), (1, 2), (2, 3)]);
    assert_eq!(model.voxels[0].a.to_bits(), 1.0_f32.to_bits());
    assert_eq!(model.voxels[7].a.to_bits(), 0.5_f32.to_bits());
    assert_eq!(model.diagnostics.duplicate_bindings, 2);
    assert_eq!(model.first_bindings[8..], [Some(1), Some(1), None]);
    assert_eq!(model.groups[2].voxel_refs[0].index, 9);
}

#[test]
fn invalid_reference_retains_group_and_index() {
    let xml = FIXTURE.replace("index=\"8\"", "index=\"11\"");
    assert!(matches!(
        Model::from_xml(&xml),
        Err(Error::MissingVoxel {
            group: 1,
            stick: 1,
            voxel: 11
        })
    ));
}

// The typed model omits comments, original formatting and extensions.
#[test]
fn forwarding_untouched_events_preserves_source_bytes() {
    let mut reader = Reader::from_str(FIXTURE);
    let mut writer = Writer::new(Vec::new());
    loop {
        let event = reader.read_event().unwrap();
        if matches!(event, Event::Eof) {
            break;
        }
        writer.write_event(event).unwrap();
    }
    assert_eq!(writer.into_inner(), FIXTURE.as_bytes());
}
