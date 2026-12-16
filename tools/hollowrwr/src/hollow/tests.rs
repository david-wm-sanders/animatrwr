use super::analyse;
use rwr_data::{
    Model,
    xml::{ModelXml, VoxelRefXml},
};
use std::fmt::Write;

const SHIFT: &str = include_str!("../../tests/fixtures/shift.xml");

fn cube(radius: i32, stick: u32, cavity: bool) -> Model {
    let mut voxels = String::new();
    let mut refs = String::new();
    let mut index = 0;
    for x in -radius..=radius {
        for y in -radius..=radius {
            for z in -radius..=radius {
                if cavity && [x, y, z] == [0; 3] {
                    continue;
                }
                write!(
                    voxels,
                    r#"<voxel x="{x}" y="{y}" z="{z}" r="1" g="0" b="0"/>"#
                )
                .unwrap();
                write!(refs, r#"<voxel index="{index}"/>"#).unwrap();
                index += 1;
            }
        }
    }
    let sticks = r#"<stick a="1" b="2"/>"#.repeat(stick as usize + 1);
    Model::from_xml(&format!(r#"<model>
        <voxels>{voxels}</voxels>
        <skeleton>
            <particle id="1" x="0" y="0" z="0"/>
            <particle id="2" x="1" y="0" z="0"/>
            {sticks}
        </skeleton>
        <skeletonVoxelBindings><group constraintIndex="{stick}">{refs}</group></skeletonVoxelBindings>
    </model>"#)).unwrap()
}

#[test]
fn adjacent_interiors_use_the_complete_occupancy_even_on_stick_32() {
    let model = cube(2, 32, false);
    let result = analyse(&model);
    let shell: Vec<_> = model
        .voxels
        .iter()
        .map(|v| v.x.abs() == 2 || v.y.abs() == 2 || v.z.abs() == 2)
        .collect();
    assert_eq!(result.eligible, 125);
    assert_eq!(result.faces, shell);
    assert_eq!(result.neighbours, shell);
}

#[test]
fn central_cavity_exposes_six_faces_and_all_26_neighbours() {
    let result = analyse(&cube(2, 0, true));
    assert_eq!(result.faces.iter().filter(|&&keep| !keep).count(), 20);
    assert!(result.neighbours.iter().all(|&kept| kept));
}

#[test]
fn original_indices_include_skipped_records_and_repeated_references() {
    let model = Model::from_xml(SHIFT).unwrap();
    let result = analyse(&model);
    assert_eq!(
        (result.eligible, result.conflicting, result.non_opaque),
        (8, 1, 1)
    );
    let mut keep = vec![true; 11];
    keep[1] = false;
    assert_eq!(result.faces, keep);
    assert_eq!(result.neighbours, vec![true; 11]);
}

#[test]
fn uncertain_voxels_neither_supply_cover_nor_get_removed() {
    let check = |xml: ModelXml| {
        let result = analyse(&xml.validate().unwrap());
        assert!(result.faces.iter().all(|&kept| kept));
        assert!(result.neighbours.iter().all(|&kept| kept));
    };
    // Index 0 covers the centre, index 1 is the centre itself.
    for index in [0, 1] {
        for alpha in [0.0, 0.5, 1.0_f32.next_down(), f32::NAN] {
            let mut xml = ModelXml::from_xml(SHIFT).unwrap();
            xml.voxels.voxels[index].a = alpha;
            check(xml);
        }
        let mut unbound = ModelXml::from_xml(SHIFT).unwrap();
        unbound.bindings.groups[0].voxel_refs.remove(index);
        check(unbound);

        let mut conflict = ModelXml::from_xml(SHIFT).unwrap();
        conflict.bindings.groups[1]
            .voxel_refs
            .push(VoxelRefXml { index });
        check(conflict);
    }
}

#[test]
fn another_stick_cannot_supply_face_or_corner_coverage() {
    for index in [0, 1] {
        let mut xml = ModelXml::from_xml(SHIFT).unwrap();
        let binding = xml.bindings.groups[0].voxel_refs.remove(index);
        xml.bindings.groups[1].voxel_refs.push(binding);
        assert!(
            analyse(&xml.validate().unwrap())
                .faces
                .iter()
                .all(|&kept| kept)
        );
    }
    let mut model = cube(1, 1, false);
    model.first_bindings[0] = Some(0);
    model.groups[0].voxel_refs.remove(0);
    model.groups.push(rwr_data::xml::GroupXml {
        constraint_index: 0,
        voxel_refs: vec![VoxelRefXml { index: 0 }],
    });
    let result = analyse(&model);
    assert!(!result.faces[13]);
    assert!(result.neighbours[13]);
}

#[test]
fn sparse_extremes_do_not_wrap_or_hide_an_enclosed_point() {
    let mut model = Model::from_xml(SHIFT).unwrap();
    for voxel in &mut model.voxels[..7] {
        voxel.x += i32::MAX - 1;
    }
    model.voxels[8].x = i32::MIN;
    assert!(!analyse(&model).faces[1]);
    model.voxels[0].x = i32::MAX - 1;
    model.voxels[1].x = i32::MAX;
    model.voxels[2].x = i32::MIN;
    for voxel in &mut model.voxels[3..7] {
        voxel.x = i32::MAX;
    }
    assert!(analyse(&model).faces[1]);
}
