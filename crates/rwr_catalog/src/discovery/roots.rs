use super::{child, decimal, local_root, ordinary, quoted_path, steam};
use crate::DiscoveryError;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Explicit directories supplement Steam discovery. Empty options use platform defaults.
#[derive(Default, Debug, Clone)]
pub struct DiscoveryOptions {
    /// Installation containing media/packages. Limits automatic Workshop discovery to this library.
    pub rwr_dir: Option<PathBuf>,
    /// Directories containing numeric Workshop item folders. Replaces automatic Workshop lookup.
    pub workshop_dirs: Vec<PathBuf>,
    /// Alias and directory containing package folders directly.
    pub asset_roots: Vec<(String, PathBuf)>,
}

/// Canonical roots, before any package directories have been enumerated.
#[derive(Default, Debug, Clone)]
pub struct DiscoveredRoots {
    pub install: Option<PathBuf>,
    pub workshop_dirs: Vec<PathBuf>,
    pub asset_roots: Vec<(String, PathBuf)>,
}

/// Source of an immediate package directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageOrigin {
    Game,
    Workshop { item_id: String },
    Named { alias: String },
}

/// Filesystem facts only. A models directory need not contain a character.
#[derive(Debug)]
pub struct PackageDirectory {
    pub origin: PackageOrigin,
    /// Canonical installation, Workshop content directory or named root.
    pub source_root: PathBuf,
    pub path: PathBuf,
    pub has_models: bool,
    pub has_maps: bool,
}

fn explicit(path: &Path, option: &'static str) -> Result<PathBuf, DiscoveryError> {
    local_root(path)
        .and_then(|root| fs::read_dir(&root).map(|_| root))
        .map_err(|source| DiscoveryError::InvalidRoot {
            option,
            path: path.to_owned(),
            source,
        })
}

fn containing_library(install: &Path) -> Option<&Path> {
    let common = install.parent()?;
    let apps = common.parent()?;
    if common.file_name()?.eq_ignore_ascii_case("common")
        && apps.file_name()?.eq_ignore_ascii_case("steamapps")
    {
        apps.parent()
    } else {
        None
    }
}

impl DiscoveryOptions {
    /// Use Steam's registry location on Windows. Missing optional libraries are harmless.
    pub fn discover(&self) -> Result<DiscoveredRoots, DiscoveryError> {
        self.discover_from_steam(steam::primary().as_deref())
    }

    /// Supply a primary Steam folder on any platform, or None to use explicit paths alone.
    pub fn discover_from_steam(
        &self,
        primary: Option<&Path>,
    ) -> Result<DiscoveredRoots, DiscoveryError> {
        let mut roots = DiscoveredRoots::default();
        let libraries = if let Some(dir) = &self.rwr_dir {
            let install = explicit(dir, "--rwr-dir")?;
            child(&install, "media/packages")
                .and_then(fs::read_dir)
                .map_err(|source| DiscoveryError::PackagesDirectory {
                    path: dir.to_owned(),
                    source,
                })?;
            let libraries = containing_library(&install)
                .map(Path::to_owned)
                .into_iter()
                .collect();
            roots.install = Some(install);
            libraries
        } else {
            let libraries = primary.map(steam::libraries).unwrap_or_default();
            roots.install = steam::installation(&libraries)
                .filter(|game| child(game, "media/packages").and_then(fs::read_dir).is_ok());
            libraries
        };

        if self.workshop_dirs.is_empty() {
            for library in libraries {
                if let Ok(dir) = child(&library, "steamapps/workshop/content/270150")
                    && let Ok(root) = local_root(&dir)
                    && !roots.workshop_dirs.contains(&root)
                {
                    roots.workshop_dirs.push(root);
                }
            }
        } else {
            for path in &self.workshop_dirs {
                let root = explicit(path, "--workshop-dir")?;
                if !roots.workshop_dirs.contains(&root) {
                    roots.workshop_dirs.push(root);
                }
            }
        }
        let mut aliases = std::collections::HashSet::new();
        for (alias, path) in &self.asset_roots {
            let key = alias.to_ascii_lowercase();
            if matches!(key.trim(), "" | "." | ".." | "game" | "workshop")
                || alias.contains(['/', '\\', '='])
                || !aliases.insert(key)
            {
                return Err(DiscoveryError::InvalidAlias(alias.clone()));
            }
            let root = explicit(path, "--asset-root")?;
            if let Some((previous, _)) = roots.asset_roots.iter().find(|(_, p)| p == &root) {
                return Err(DiscoveryError::DuplicateRoot {
                    first: previous.clone(),
                    second: alias.clone(),
                    path: root,
                });
            }
            roots.asset_roots.push((alias.clone(), root));
        }
        Ok(roots)
    }
}

fn directories(parent: &Path) -> io::Result<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if entry
            .metadata()
            .and_then(ordinary)
            .is_ok_and(|meta| meta.is_dir())
        {
            dirs.push(entry.path());
        }
    }
    dirs.sort();
    Ok(dirs)
}

impl DiscoveredRoots {
    /// Enumerate one level of packages, without reading configs, model XML or animations.
    pub fn packages(&self) -> io::Result<Vec<PackageDirectory>> {
        let mut packages = Vec::new();
        let mut collect = |source: &Path, parent: &Path, origin: PackageOrigin| -> io::Result<()> {
            for path in directories(parent)? {
                packages.push(PackageDirectory {
                    source_root: source.to_owned(),
                    origin: origin.clone(),
                    has_models: child(&path, "models").is_ok_and(|p| p.is_dir()),
                    has_maps: child(&path, "maps").is_ok_and(|p| p.is_dir()),
                    path,
                });
            }
            Ok(())
        };
        if let Some(game) = &self.install {
            collect(game, &child(game, "media/packages")?, PackageOrigin::Game)?;
        }
        for root in &self.workshop_dirs {
            for item in directories(root)? {
                let Some(id) = item
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| decimal(s))
                else {
                    continue;
                };
                let Ok(parent) = child(&item, "media/packages") else {
                    continue;
                };
                if let Err(e) = collect(
                    root,
                    &parent,
                    PackageOrigin::Workshop { item_id: id.into() },
                ) {
                    eprintln!("[discovery] Skipping {}: {e}", quoted_path(&parent));
                }
            }
        }
        for (alias, dir) in &self.asset_roots {
            collect(
                dir,
                dir,
                PackageOrigin::Named {
                    alias: alias.clone(),
                },
            )?;
        }
        Ok(packages)
    }
}
