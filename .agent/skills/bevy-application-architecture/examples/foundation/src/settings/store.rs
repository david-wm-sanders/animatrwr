//! One sparse key in a user-editable document. No Bevy or translation dependencies.
use simulation::Speed;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use thiserror::Error;
use toml_edit::{DocumentMut, Item, Value};

const KEY: &str = "rotation_speed";
const DEFAULTS: &str = include_str!("../../assets/defaults.toml");

#[derive(Debug, Error)]
pub(crate) enum Problem {
    #[error("Could not read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("Invalid TOML in {path}: {source}")]
    Syntax {
        path: PathBuf,
        source: toml_edit::TomlError,
    },
    #[error("Invalid rotation_speed in {0}")]
    Invalid(PathBuf),
    #[error("{0} changed since loading")]
    Changed(PathBuf),
    #[error("Could not save {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
}

fn parse(source: &str, path: &Path) -> Result<DocumentMut, Problem> {
    source.parse().map_err(|source| Problem::Syntax {
        path: path.into(),
        source,
    })
}

fn speed(item: &Item) -> Option<Speed> {
    Speed::new(item.as_integer()? as f64)
}

pub(super) fn default_speed() -> Speed {
    let doc = DEFAULTS
        .parse::<DocumentMut>()
        .expect("embedded defaults must parse");
    doc.get(KEY)
        .and_then(speed)
        .expect("embedded speed must be valid")
}

fn read(path: &Path) -> Result<Option<String>, Problem> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Problem::Read {
            path: path.into(),
            source,
        }),
    }
}

pub(super) struct Store {
    path: PathBuf,
    original: Option<String>,
}

impl Store {
    pub fn open(path: PathBuf) -> Result<(Self, Option<Speed>), Problem> {
        let original = read(&path)?;
        let doc = parse(original.as_deref().unwrap_or(""), &path)?;
        let saved = doc
            .get(KEY)
            .map(|item| speed(item).ok_or_else(|| Problem::Invalid(path.clone())))
            .transpose()?;
        Ok((Self { path, original }, saved))
    }

    pub fn save(&mut self, value: Option<Speed>) -> Result<(), Problem> {
        if value.is_none() && self.original.is_none() {
            return Ok(());
        }
        let mut doc = parse(self.original.as_deref().unwrap_or(DEFAULTS), &self.path)?;
        if let Some(speed) = value {
            let mut next = Value::from(i64::from(speed.degrees()));
            if let Some(previous) = doc.get(KEY).and_then(Item::as_value) {
                *next.decor_mut() = previous.decor().clone();
            }
            doc[KEY] = Item::Value(next);
        } else {
            doc.remove(KEY);
        }
        let text = doc.to_string();
        let failure = |source| Problem::Write {
            path: self.path.clone(),
            source,
        };
        let dir = self.path.parent().unwrap_or(Path::new("."));
        let mut temp = NamedTempFile::new_in(dir).map_err(failure)?;
        temp.write_all(text.as_bytes()).map_err(failure)?;
        temp.as_file().sync_all().map_err(failure)?;

        // Detect intervening edits as late as possible. This is not a file lock.
        if read(&self.path)? != self.original {
            return Err(Problem::Changed(self.path.clone()));
        }
        if self.original.is_some() {
            temp.persist(&self.path)
        } else {
            temp.persist_noclobber(&self.path)
        }
        .map_err(|error| failure(error.error))?;
        self.original = Some(text);
        Ok(())
    }
}
