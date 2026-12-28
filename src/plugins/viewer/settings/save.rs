//! Publish validated settings for both Apply and toolbar autosave.
use super::{DEFAULTS, SettingsEdits, SettingsError, SettingsSource, ViewerSettings, overlay};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use thiserror::Error;

/// A failed save leaves the saved resource unchanged. The caller keeps its edits.
#[derive(Debug, Error)]
pub enum SaveError {
    /// Persistence was disabled for this session.
    #[error("settings are disabled by --no-settings")]
    Disabled,
    /// The original load failed. Never overwrite a file we could not interpret.
    #[error("saving is blocked until the settings load error is resolved")]
    Blocked,
    /// The proposed document failed validation.
    #[error(transparent)]
    Invalid(#[from] SettingsError),
    /// The document no longer matches the last successful load or save.
    #[error("{0} changed outside this session, reload before applying changes")]
    Changed(PathBuf),
    /// Unable to commit the file.
    #[error("could not save {path}: {source}")]
    Write {
        /// Destination document.
        path: PathBuf,
        /// Filesystem failure.
        source: io::Error,
    },
}

impl ViewerSettings {
    /// Persist a draft and refresh only the saved preferences. The caller controls
    /// preview and session overrides. Returns whether a file was written.
    pub fn apply(&mut self, edits: SettingsEdits) -> Result<bool, SaveError> {
        let (path, original) = match &mut self.source {
            SettingsSource::Disabled => return Err(SaveError::Disabled),
            SettingsSource::Blocked(_) => return Err(SaveError::Blocked),
            SettingsSource::File { path, original } => (path, original),
        };
        let invalid = |source| SettingsError::Invalid {
            path: path.clone(),
            source,
        };
        let Some(text) = edits
            .render(original.as_deref(), self.saved)
            .map_err(invalid)?
        else {
            return Ok(false);
        };
        // Run the same validation as startup before creating any directories.
        let base = toml::from_str(DEFAULTS).map_err(|e| invalid(e.into()))?;
        let saved = overlay(base, &text).map_err(invalid)?;
        publish(path, original.as_deref(), |temp| {
            temp.write_all(text.as_bytes())
        })?;
        *original = Some(text);
        self.saved = saved;
        Ok(true)
    }
}

fn publish(
    path: &Path,
    original: Option<&str>,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), SaveError> {
    let failure = |source| SaveError::Write {
        path: path.to_owned(),
        source,
    };
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(failure)?;
    let mut temp = NamedTempFile::new_in(parent).map_err(failure)?;
    write(temp.as_file_mut()).map_err(failure)?;
    temp.as_file().sync_all().map_err(failure)?;

    // Lock a stable sibling because replacing the document changes its file
    // identity. The OS releases the lock even if the process dies.
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_added_extension("lock"))
        .map_err(failure)?;
    lock.try_lock().map_err(|e| failure(e.into()))?;
    let changed = || SaveError::Changed(path.to_owned());
    if let Some(expected) = original {
        let metadata = match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(changed()),
            result => result.map_err(failure)?,
        };
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err(failure(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "expected a writable, regular settings file",
            )));
        }
        temp.as_file()
            .set_permissions(metadata.permissions())
            .map_err(failure)?;
        if fs::read(path).map_err(failure)? != expected.as_bytes() {
            return Err(changed());
        }
        temp.persist(path).map_err(|e| failure(e.error))?;
    } else {
        temp.persist_noclobber(path).map_err(|e| {
            if e.error.kind() == io::ErrorKind::AlreadyExists {
                changed()
            } else {
                failure(e.error)
            }
        })?;
    }
    Ok(())
}

#[test]
fn interrupted_write_drops_the_temporary_sibling() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.toml");
    let old = "schema_version = 1\n";
    fs::write(&path, old).unwrap();
    let result = publish(&path, Some(old), |file| {
        file.write_all(b"[camera")?;
        Err(io::Error::from(io::ErrorKind::Interrupted))
    });
    assert!(matches!(result, Err(SaveError::Write { .. })));
    assert_eq!(fs::read_to_string(path).unwrap(), old);
    assert_eq!(temp.path().read_dir().unwrap().count(), 1);
}
