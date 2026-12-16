//! Edit only the spans identified by the XML reader. Keep the original spelling
//! of every untouched record, including the complete skeleton.
mod layout;

use layout::Layout;
use rwr_data::Model;
use std::{fs, io::Write, path::Path};
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn save(source: &str, model: &Model, keep: &[bool], path: &Path) -> Result<()> {
    if path.try_exists()? {
        return Err("destination already exists, choose a new output path".into());
    }
    let layout = Layout::read(source)?;
    let mut next = 0;
    let indices: Vec<_> = keep
        .iter()
        .map(|&retain| {
            retain.then(|| {
                let index = next;
                next += 1;
                index
            })
        })
        .collect();
    publish(
        path,
        |out| layout.rewrite(source, &indices, out),
        |written| verify(model, &indices, &source[layout.skeleton.clone()], written),
    )
}

fn publish(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> Result<()>,
    validate: impl FnOnce(&str) -> Result<()>,
) -> Result<()> {
    let parent = path.parent().ok_or("missing destination directory")?;
    let mut file = NamedTempFile::new_in(parent)?;
    {
        let mut out = std::io::BufWriter::new(&mut file);
        write(&mut out)?;
        out.flush()?;
    }
    validate(&fs::read_to_string(file.path())?)?;
    // The early existence check is only a courtesy. Another writer may have
    // created the destination during validation.
    // Drop the failed temporary file here even when the caller keeps the error.
    file.persist_noclobber(path).map_err(|err| err.error)?;
    Ok(())
}

fn verify(
    original: &Model,
    indices: &[Option<usize>],
    skeleton: &str,
    written: &str,
) -> Result<()> {
    let output = Model::from_xml(written)?;
    if &written[Layout::read(written)?.skeleton] != skeleton
        || output.particles != original.particles
        || output.sticks != original.sticks
    {
        return Err("skeleton changed during export".into());
    }
    let retained = original
        .voxels
        .iter()
        .zip(indices)
        .filter_map(|(voxel, index)| index.map(|_| voxel));
    if !retained.eq(&output.voxels) {
        return Err("retained voxels changed during export".into());
    }
    if original.groups.len() != output.groups.len() {
        return Err("binding group count changed during export".into());
    }
    for (group, (before, after)) in original.groups.iter().zip(&output.groups).enumerate() {
        let expected = before.voxel_refs.iter().filter_map(|r| indices[r.index]);
        if before.constraint_index != after.constraint_index
            || !expected.eq(after.voxel_refs.iter().map(|r| r.index))
        {
            return Err(format!("unexpected bindings in group {group}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Layout, Model, fs, publish, verify};

    #[test]
    fn interrupted_write_and_late_destination_leave_no_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.xml");
        let failure = publish(
            &path,
            |out| {
                out.write_all(b"<model>")?;
                out.flush()?;
                Err("simulated write failure".into())
            },
            |_| panic!("unexpected validation"),
        );
        assert!(failure.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        let race = publish(
            &path,
            |_| Ok(()),
            |_| {
                fs::write(&path, "another writer")?;
                Ok(())
            },
        );
        assert!(race.is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "another writer");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn reject_even_a_formatting_change_in_the_skeleton_before_publication() {
        let src = include_str!("../tests/fixtures/shift.xml");
        let model = Model::from_xml(src).unwrap();
        let skeleton = &src[Layout::read(src).unwrap().skeleton];
        let indices: Vec<_> = (0..model.voxels.len()).map(Some).collect();
        let dir = tempfile::tempdir().unwrap();
        let result = publish(
            &dir.path().join("out.xml"),
            |out| {
                out.write_all(src.replace("invMass=\"1\"", "invMass=\"1.0\"").as_bytes())?;
                Ok(())
            },
            |written| verify(&model, &indices, skeleton, written),
        );
        assert!(result.unwrap_err().to_string().contains("skeleton changed"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
