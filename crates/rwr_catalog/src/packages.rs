//! Resolve package and file names only against the discovered inventory.
use crate::{
    Catalog, CompatibilityError, DiscoveryError, PackageCandidate, SelectionError,
    discovery::{self, DiscoveredRoots, PackageDirectory, PackageOrigin, ScanCounts},
};
use std::{
    collections::HashMap,
    fmt, fs, io,
    path::{Path, PathBuf},
};

/// A qualified selector with original spelling and portable separators.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PackageKey(String);

impl PackageKey {
    fn new(dir: &PackageDirectory) -> Option<Self> {
        let name = dir.path.file_name()?.to_str()?;
        if name.contains(['\\', ':']) {
            return None;
        }
        let prefix = match &dir.origin {
            PackageOrigin::Game => "game".to_owned(),
            PackageOrigin::Workshop { item_id } => format!("workshop/{item_id}"),
            PackageOrigin::Named { alias } => alias.clone(),
        };
        Some(Self(format!("{prefix}/{name}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn name(&self) -> &str {
        self.0
            .rsplit_once('/')
            .map_or(self.as_str(), |(_, name)| name)
    }
}

impl fmt::Display for PackageKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One physical directory can also have explicit aliases via named roots.
#[derive(Debug)]
pub struct DiscoveredPackage {
    pub key: PackageKey,
    pub aliases: Vec<PackageKey>,
    pub directory: PackageDirectory,
}

impl DiscoveredPackage {
    /// Read only the optional display label. Folder names remain authoritative.
    pub fn display_name(&self) -> Option<String> {
        use quick_xml::{Reader, XmlVersion, events::Event};
        let path = discovery::child(&self.checked_directory().ok()?, "package_config.xml").ok()?;
        let xml = fs::read_to_string(path).ok()?;
        let mut reader = Reader::from_str(&xml);
        loop {
            match reader.read_event().ok()? {
                Event::Start(tag) | Event::Empty(tag) if tag.name().as_ref() == "package" => {
                    let name = tag.try_get_attribute("name").ok()??;
                    let value = name.normalized_value(XmlVersion::Implicit1_0).ok()?;
                    let label = value.split_whitespace().collect::<Vec<_>>().join(" ");
                    return (!label.is_empty()).then_some(label);
                }
                Event::Start(_) | Event::Empty(_) | Event::Eof => return None,
                _ => {}
            }
        }
    }

    fn keys(&self) -> impl Iterator<Item = &PackageKey> {
        std::iter::once(&self.key).chain(&self.aliases)
    }

    // An installation or Workshop update can replace a folder after indexing.
    fn checked_directory(&self) -> Result<PathBuf, DiscoveryError> {
        AssetLocation::new(&self.directory, &self.directory.path)?
            .checked_path()
            .map_err(|source| DiscoveryError::PackageAccess {
                package: self.key.clone(),
                source,
            })
    }

    /// Search only this package. No XML is read.
    pub fn local_animations(&self) -> Result<Option<AssetLocation>, DiscoveryError> {
        discovery::local_animations(&self.checked_directory()?)?
            .map(|path| AssetLocation::new(&self.directory, &path))
            .transpose()
    }

    /// Paths indexed relative to models/, independent of library availability.
    pub fn scan_models(&self) -> Result<(Catalog, ScanCounts), DiscoveryError> {
        if !self.directory.has_models {
            return Ok((Catalog::default(), ScanCounts::default()));
        }
        let root = self.checked_directory()?;
        let folder = root.join("models");
        let scan = discovery::child(&root, "models")
            .and_then(|dir| discovery::scan_models(&dir, self.key.as_str()))
            .map_err(|source| DiscoveryError::PackageScan {
                package: self.key.clone(),
                source,
            })?;
        Ok((Catalog::relative_to(&folder, scan.files, None), scan.counts))
    }
}

/// Directory index. Constructing it does not read model or animation XML.
#[derive(Debug)]
pub struct PackageIndex {
    packages: Vec<DiscoveredPackage>,
}

impl PackageIndex {
    pub fn new(roots: &DiscoveredRoots) -> Result<Self, DiscoveryError> {
        let mut dirs = roots.packages()?;
        dirs.sort_by_cached_key(|dir| {
            let origin = match &dir.origin {
                PackageOrigin::Game => (0, 0, String::new()),
                PackageOrigin::Workshop { item_id } => (
                    1,
                    item_id.parse::<u64>().unwrap_or(u64::MAX),
                    item_id.clone(),
                ),
                PackageOrigin::Named { alias } => (2, 0, alias.to_ascii_lowercase()),
            };
            (
                origin,
                dir.path
                    .file_name()
                    .map(std::ffi::OsStr::to_ascii_lowercase),
                dir.path.clone(),
            )
        });
        let mut packages: Vec<DiscoveredPackage> = vec![];
        let mut seen = HashMap::<PathBuf, usize>::new();
        for directory in dirs {
            let Some(key) = PackageKey::new(&directory) else {
                eprintln!(
                    "[discovery] Unsupported package name: {}",
                    discovery::quoted_path(&directory.path)
                );
                continue;
            };
            // Roots are canonical and directory traversal excludes links.
            if let Some(&index) = seen.get(&directory.path) {
                packages[index].aliases.push(key);
            } else {
                seen.insert(directory.path.clone(), packages.len());
                packages.push(DiscoveredPackage {
                    key,
                    directory,
                    aliases: vec![],
                });
            }
        }
        Ok(Self { packages })
    }

    pub fn packages(&self) -> &[DiscoveredPackage] {
        &self.packages
    }

    /// Qualified spellings match exactly first. Bare names must be unique even across origins.
    pub fn package(&self, selector: &str) -> Result<&DiscoveredPackage, SelectionError> {
        let qualified = selector.contains('/');
        let mut matches: Vec<_> = self
            .packages
            .iter()
            .filter(|p| {
                if qualified {
                    p.keys().any(|k| k.as_str().eq_ignore_ascii_case(selector))
                } else {
                    p.key.name().eq_ignore_ascii_case(selector)
                }
            })
            .collect();
        if qualified
            && matches
                .iter()
                .any(|p| p.keys().any(|k| k.as_str() == selector))
        {
            matches.retain(|p| p.keys().any(|k| k.as_str() == selector));
        }
        match matches.as_slice() {
            [] => Err(SelectionError::PackageNotFound(selector.into())),
            [p] => Ok(p),
            _ => Err(SelectionError::AmbiguousPackage {
                selector: selector.into(),
                candidates: matches
                    .into_iter()
                    .map(|package| PackageCandidate {
                        keys: package.keys().cloned().collect(),
                        path: package.directory.path.clone(),
                    })
                    .collect(),
            }),
        }
    }

    /// Resolve paths before parsing. Never try a second library on failure.
    pub fn resolve(
        &self,
        selector: &str,
        animations_from: Option<&str>,
    ) -> Result<ResolvedPackage<'_>, SelectionError> {
        let package = self.package(selector)?;
        let (library, origin) = match animations_from {
            Some(key) => (self.package(key)?, AnimationOrigin::Explicit),
            None => (package, AnimationOrigin::Local),
        };
        let animations = library
            .local_animations()?
            .ok_or_else(|| SelectionError::MissingLibrary(library.key.clone()))?;
        let (models, counts) = package.scan_models()?;
        if models.models().is_empty() {
            return Err(SelectionError::NoCharacters(package.key.clone()));
        }
        Ok(ResolvedPackage {
            package,
            library,
            origin,
            animations,
            counts,
            models,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationOrigin {
    Local,
    Explicit,
}

/// Canonical source root and indexed source-relative file for cross-root requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetLocation {
    root: PathBuf,
    relative: PathBuf,
}

impl AssetLocation {
    pub(crate) fn new(dir: &PackageDirectory, path: &Path) -> Result<Self, DiscoveryError> {
        let relative = path
            .strip_prefix(&dir.source_root)
            .map_err(|source| DiscoveryError::OutsideRoot {
                path: path.to_owned(),
                root: dir.source_root.clone(),
                source,
            })?
            .to_owned();
        Ok(Self {
            root: dir.source_root.clone(),
            relative,
        })
    }

    pub(crate) fn read_for(&self, package: &PackageKey) -> Result<String, CompatibilityError> {
        self.read().map_err(|source| CompatibilityError::Read {
            package: package.clone(),
            path: self.relative.clone(),
            source,
        })
    }

    pub(crate) fn animation_error(
        &self,
        library: &PackageKey,
        source: rwr_data::Error,
    ) -> CompatibilityError {
        CompatibilityError::InvalidAnimations {
            package: library.clone(),
            path: self.relative.clone(),
            source,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn relative(&self) -> &Path {
        &self.relative
    }

    fn checked_path(&self) -> io::Result<PathBuf> {
        let relative = self
            .relative
            .to_str()
            .ok_or_else(|| io::Error::other("Non-UTF-8 asset path"))?;
        let path = discovery::child(&self.root, relative)?;
        if path != self.root.join(&self.relative) {
            return Err(io::Error::other("Unexpected asset path separator"));
        }
        Ok(path)
    }

    /// Recheck every component before reading an indexed file.
    pub fn read(&self) -> io::Result<String> {
        fs::read_to_string(self.checked_path()?)
    }
}

#[derive(Debug)]
pub struct ResolvedPackage<'a> {
    pub package: &'a DiscoveredPackage,
    pub library: &'a DiscoveredPackage,
    pub origin: AnimationOrigin,
    pub animations: AssetLocation,
    pub counts: ScanCounts,
    pub(crate) models: Catalog,
}

impl ResolvedPackage<'_> {
    pub fn models(&self) -> &[PathBuf] {
        self.models.models()
    }

    /// Accept a unique stem or the exact indexed path relative to models/, including extension.
    pub fn model(&self, name: &str) -> Result<AssetLocation, SelectionError> {
        let path = self.models.model_path(name)?;
        let dir = &self.package.directory;
        Ok(AssetLocation::new(
            dir,
            &dir.path.join("models").join(path),
        )?)
    }

    /// Parse and validate the selected library independently of Bevy.
    pub fn load_animations(&self) -> Result<rwr_data::AnimationSet, CompatibilityError> {
        let xml = self.animations.read_for(&self.library.key)?;
        rwr_data::AnimationSet::from_xml(&xml)
            .map_err(|source| self.animations.animation_error(&self.library.key, source))
    }

    /// Load a single pair, checking the character against the chosen library.
    pub fn load_pair(
        &self,
        name: &str,
    ) -> Result<(rwr_data::Model, rwr_data::AnimationSet), CompatibilityError> {
        let location = self.model(name)?;
        let animations = self.load_animations()?;
        let required = animations
            .required_particles()
            .map_err(|source| self.animations.animation_error(&self.library.key, source))?;
        let xml = location.read_for(&self.package.key)?;
        let model =
            rwr_data::Model::from_xml(&xml).map_err(|source| CompatibilityError::InvalidModel {
                package: self.package.key.clone(),
                path: location.relative,
                source,
            })?;
        if model.particles.len() != required {
            return Err(CompatibilityError::Incompatible {
                name: name.into(),
                package: self.package.key.clone(),
                actual: model.particles.len(),
                library: self.library.key.clone(),
                required,
            });
        }
        Ok((model, animations))
    }
}
