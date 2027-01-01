//! Discover game, Workshop and named roots independently of model loading.
//! Discovery diagnostics go to stderr so tools can use stdout for results.
use crate::DiscoveryError;
use std::{
    fs, io,
    path::{Path, PathBuf},
};
mod roots;
mod steam;
pub use roots::{DiscoveredRoots, DiscoveryOptions, PackageDirectory, PackageOrigin};

const VANILLA_PACKAGE: &str = "game/vanilla";

// Keep canonical paths for filesystem operations. Only shorten local Windows
// drive paths in diagnostics, leaving other namespaces intact.
pub(crate) fn quoted_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(prefix)) = path.components().next()
        && matches!(prefix.kind(), std::path::Prefix::VerbatimDisk(_))
        && let Some(drive) = text.strip_prefix(r"\\?\")
    {
        return format!("\"{drive}\"");
    }
    format!("\"{text}\"")
}

/// Uses an explicit installation directory or, on Windows, searches Steam libraries.
///
/// Returns `None` for an invalid override or when detection fails.
pub fn find_rwr_install_path(override_path: Option<&Path>) -> Option<PathBuf> {
    installation(override_path)
        .inspect_err(|error| {
            if override_path.is_some() {
                eprintln!("[discovery] ERROR: {error}");
            }
        })
        .ok()
}

pub(crate) fn installation(override_path: Option<&Path>) -> Result<PathBuf, DiscoveryError> {
    if let Some(path) = override_path {
        local_root(path).map_err(|source| DiscoveryError::InvalidRoot {
            option: "--rwr-dir",
            path: path.to_owned(),
            source,
        })?;
        #[cfg(windows)]
        let path = PathBuf::from(path.to_string_lossy().replace('/', "\\"));
        #[cfg(not(windows))]
        let path = path.to_path_buf();
        eprintln!(
            "[discovery] Using manually configured RWR install directory: {}",
            quoted_path(&path)
        );
        return Ok(path);
    }
    let game = steam::primary()
        .and_then(|primary| steam::installation(&steam::libraries(&primary)))
        .ok_or(DiscoveryError::InstallationNotFound)?;
    eprintln!(
        "[discovery] Found RWR installation at {}",
        quoted_path(&game)
    );
    Ok(game)
}

fn decimal(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

fn local_root(path: &Path) -> io::Result<PathBuf> {
    #[cfg(windows)]
    fn check_drive(path: &Path) -> io::Result<()> {
        use std::path::{Component, Prefix};
        if let Some(Component::Prefix(p)) = path.components().next()
            && !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        {
            return Err(io::Error::other("expected a local drive"));
        }
        Ok(())
    }
    #[cfg(windows)]
    check_drive(path)?;
    let root = path.canonicalize()?;
    #[cfg(windows)]
    check_drive(&root)?;
    if !root.is_dir() {
        return Err(io::Error::from(io::ErrorKind::NotADirectory));
    }
    Ok(root)
}

// Inspect metadata without following links. DirEntry caches this on Windows.
fn ordinary(meta: fs::Metadata) -> io::Result<fs::Metadata> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("skipping Windows reparse point"));
        }
    }
    if !meta.is_file() && !meta.is_dir() {
        return Err(io::Error::other("skipping link or special file"));
    }
    Ok(meta)
}

// Check every intermediate component, including fixed folders such as media/packages.
pub(crate) fn child(root: &Path, relative: &str) -> io::Result<PathBuf> {
    let mut path = root.to_owned();
    for part in relative.split(['/', '\\']) {
        if matches!(part, "" | "." | "..") || part.contains(':') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a relative child path",
            ));
        }
        path.push(part);
        ordinary(fs::symlink_metadata(&path)?)?;
    }
    Ok(path)
}

/// Lists sorted vanilla model XML candidates containing skeleton and stick tags.
///
/// Excludes the vanilla `models/soldier_invisible.xml` placeholder.
/// Full binding and particle validation happens during asset loading.
///
/// # Errors
///
/// Returns an I/O error if a directory or directory entry cannot be read.
/// Unreadable individual XML files are counted and skipped.
pub fn discover_vanilla_models(install_dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let models_dir = child(install_dir, "media/packages/vanilla/models")?;
    Ok(scan_models(&models_dir, VANILLA_PACKAGE)?.files)
}

/// Candidate scan totals, before asset validation.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanCounts {
    pub xml: usize,
    pub meshes: usize,
    pub other_files: usize,
    pub other_roots: usize,
    pub without_sticks: usize,
    /// Known non-renderable placeholders included in the XML total.
    pub placeholders: usize,
    pub unreadable: usize,
}

pub(crate) struct ModelScan {
    pub files: Vec<PathBuf>,
    pub counts: ScanCounts,
}

pub(crate) fn scan_models(models_dir: &Path, package_key: &str) -> io::Result<ModelScan> {
    eprintln!(
        "[discovery] Scanning RWR model directory {}",
        quoted_path(models_dir)
    );
    let mut files = Vec::new();
    let vanilla = package_key.eq_ignore_ascii_case(VANILLA_PACKAGE);
    let mut pending = vec![models_dir.to_owned()];
    let mut counts = ScanCounts::default();
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|error| {
            eprintln!(
                "[discovery] ERROR: Cannot read model directory {}: {error}",
                quoted_path(&dir)
            );
            error
        })?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            let Ok(meta) = entry.metadata().and_then(ordinary) else {
                continue;
            };
            if meta.is_dir() {
                if !entry.file_name().eq_ignore_ascii_case("packages") {
                    pending.push(path);
                }
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("mesh"))
            {
                counts.meshes += 1;
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
            {
                counts.xml += 1;
                // Vanilla parks one transparent voxel at Z=10,000. Other packages
                // and nested folders may use the same name for real characters.
                if vanilla
                    && dir == models_dir
                    && entry
                        .file_name()
                        .eq_ignore_ascii_case("soldier_invisible.xml")
                {
                    counts.placeholders += 1;
                    eprintln!(
                        "[discovery] Skipping invisible placeholder {}",
                        quoted_path(&path)
                    );
                    continue;
                }
                if let Ok(xml) = std::fs::read_to_string(&path) {
                    let root = rwr_data::xml_root_tag(&xml);
                    if root.as_deref() != Some("model") {
                        counts.other_roots += 1;
                    } else if !xml.contains("<skeleton") || !xml.contains("<stick") {
                        counts.without_sticks += 1;
                    } else {
                        files.push(path);
                    }
                } else {
                    counts.unreadable += 1;
                }
            } else {
                counts.other_files += 1;
            }
        }
    }
    files.sort();
    eprintln!(
        "[discovery] Model scan: {} candidates; skipped: {} XML with non-model roots, {} models without skeleton sticks, {} placeholders, {} unreadable XML, {} .mesh files, {} other files (scanned {} XML total)",
        files.len(),
        counts.other_roots,
        counts.without_sticks,
        counts.placeholders,
        counts.unreadable,
        counts.meshes,
        counts.other_files,
        counts.xml
    );
    Ok(ModelScan { files, counts })
}

/// Searches the vanilla package for `soldier_animations.xml`.
///
/// Returns `None` if traversal fails or the file is missing.
pub fn find_soldier_animations(install_dir: &Path) -> Option<PathBuf> {
    try_find_soldier_animations(install_dir)
        .inspect_err(|e| eprintln!("[discovery] Cannot resolve vanilla animations: {e}"))
        .ok()
        .flatten()
}

pub(crate) fn try_find_soldier_animations(
    install_dir: &Path,
) -> Result<Option<PathBuf>, DiscoveryError> {
    let root = child(install_dir, "media/packages/vanilla").map_err(|source| {
        DiscoveryError::ScanAnimations {
            root: install_dir.to_owned(),
            source,
        }
    })?;
    local_animations(&root)
}

/// Prefer a direct models/ match. Only search other locations if that tier is empty.
pub(crate) fn local_animations(root: &Path) -> Result<Option<PathBuf>, DiscoveryError> {
    let mut candidates =
        animation_candidates(root).map_err(|source| DiscoveryError::ScanAnimations {
            root: root.to_owned(),
            source,
        })?;
    match candidates.len() {
        0 => Ok(None),
        1 => Ok(candidates.pop()),
        _ => Err(DiscoveryError::AmbiguousAnimations { candidates }),
    }
}

fn animation_candidates(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut candidates = Vec::new();
    let mut direct = Vec::new();
    let mut preferred = vec![root.to_owned()];
    let mut other = Vec::new();
    // Visit the root and its direct models folders before descending elsewhere.
    while let Some(dir) = preferred.pop().or_else(|| other.pop()) {
        let conventional = dir.parent() == Some(root)
            && dir
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("models"));
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Ok(meta) = entry.metadata().and_then(ordinary) else {
                continue;
            };
            if meta.is_dir() {
                if dir == root && name.eq_ignore_ascii_case("models") {
                    preferred.push(entry.path());
                } else if !name.eq_ignore_ascii_case("packages") {
                    other.push(entry.path());
                }
            } else if name.eq_ignore_ascii_case("soldier_animations.xml") {
                if conventional {
                    direct.push(entry.path());
                } else {
                    candidates.push(entry.path());
                }
            }
        }
        if preferred.is_empty() && !direct.is_empty() {
            candidates = direct;
            break;
        }
    }
    candidates.sort();
    Ok(candidates)
}

#[test]
fn diagnostics_quote_paths_with_spaces() {
    assert_eq!(
        quoted_path(Path::new("my models/test.xml")),
        "\"my models/test.xml\""
    );
}

#[cfg(windows)]
#[test]
fn diagnostics_shorten_only_verbatim_drive_paths() {
    let ordinary = Path::new(r"C:\Program Files (x86)\Steam");
    let canonical = Path::new(r"\\?\C:\Program Files (x86)\Steam");
    assert_eq!(quoted_path(canonical), quoted_path(ordinary));
    assert_eq!(quoted_path(canonical), r#""C:\Program Files (x86)\Steam""#);
    let unc = Path::new(r"\\?\UNC\server\share");
    assert_eq!(quoted_path(unc), r#""\\?\UNC\server\share""#);
}
