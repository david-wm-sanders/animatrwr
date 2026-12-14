//! Resolve the game installation and find vanilla model and animation XML.
//! Discovery runs before the Bevy logger starts, so diagnostics go to stderr.
use bevy::prelude::*;
use std::path::{Path, PathBuf};

const RWR_APP_ID: &str = "270150";

/// Uses an explicit installation directory or, on Windows, searches Steam libraries.
///
/// Returns `None` for an invalid override or when detection fails.
pub fn find_rwr_install_path(override_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = override_path {
        if path.is_dir() {
            #[cfg(windows)]
            let path = PathBuf::from(path.to_string_lossy().replace('/', "\\"));
            #[cfg(not(windows))]
            let path = path.to_path_buf();
            eprintln!(
                "[discovery] Using manually configured RWR install directory: {}",
                path.display()
            );
            return Some(path);
        }
        eprintln!(
            "[discovery] ERROR: --rwr-dir path does not exist or is not a directory: {}",
            path.display()
        );
        return None;
    }
    #[cfg(windows)]
    {
        find_windows_steam_game()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn find_windows_steam_game() -> Option<PathBuf> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};

    eprintln!(
        "[discovery] Looking up Steam install path in HKCU\\Software\\Valve\\Steam\\SteamPath"
    );
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Valve\\Steam")
        .map_err(|error| eprintln!("[discovery] ERROR: Steam registry key not available: {error}"))
        .ok()?;
    let steam_path: String = key
        .get_value("SteamPath")
        .map_err(|error| {
            eprintln!("[discovery] ERROR: SteamPath registry value not available: {error}")
        })
        .ok()?;
    let steam_path = PathBuf::from(steam_path.replace('/', "\\"));
    eprintln!(
        "[discovery] Steam installation found at {}",
        steam_path.display()
    );
    let library_file = steam_path.join("steamapps").join("libraryfolders.vdf");
    let library_text = std::fs::read_to_string(&library_file)
        .map_err(|error| {
            eprintln!(
                "[discovery] ERROR: Could not read Steam library list {}: {error}",
                library_file.display()
            )
        })
        .ok()?;
    let mut libraries = vec![steam_path];
    libraries.extend(
        library_paths(&library_text)
            .into_iter()
            .map(|path| PathBuf::from(path.replace('/', "\\"))),
    );
    libraries.sort();
    libraries.dedup();
    eprintln!(
        "[discovery] Checking {} Steam library folders for RWR app {RWR_APP_ID}",
        libraries.len()
    );

    for library in libraries {
        let manifest = library
            .join("steamapps")
            .join(format!("appmanifest_{RWR_APP_ID}.acf"));
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            eprintln!("[discovery] No RWR app manifest at {}", manifest.display());
            continue;
        };
        if let Some(install_dir) = vdf_values_for_key(&text, "installdir").first() {
            let path = library.join("steamapps").join("common").join(install_dir);
            if path.is_dir() {
                eprintln!(
                    "[discovery] Found RWR app manifest; game install directory is {}",
                    path.display()
                );
                return Some(path);
            }
            eprintln!(
                "[discovery] ERROR: RWR manifest installdir points to a missing directory: {}",
                path.display()
            );
        } else {
            eprintln!(
                "[discovery] ERROR: Found RWR app manifest in {} but it has no installdir value",
                library.display()
            );
        }
    }
    eprintln!(
        "[discovery] ERROR: RWR app {RWR_APP_ID} was not found in the checked Steam libraries"
    );
    None
}

#[cfg(windows)]
fn vdf_values_for_key(text: &str, key: &str) -> Vec<String> {
    let tokens = tokenize_vdf(text);
    tokens
        .windows(2)
        .filter(|pair| pair[0] == key)
        .map(|pair| pair[1].clone())
        .collect()
}

#[cfg(windows)]
fn library_paths(text: &str) -> Vec<String> {
    tokenize_vdf(text)
        .windows(2)
        .filter(|pair| pair[0] == "path" || pair[0].parse::<u32>().is_ok())
        .map(|pair| pair[1].clone())
        .collect()
}

#[cfg(windows)]
fn tokenize_vdf(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                let mut token = String::new();
                while let Some(ch) = chars.next() {
                    match ch {
                        '\\' => match chars.next() {
                            Some(escaped) => token.push(escaped),
                            None => break,
                        },
                        '"' => break,
                        other => token.push(other),
                    }
                }
                tokens.push(token);
            }
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    tokens
}

/// Lists sorted vanilla model XML candidates containing skeleton and stick tags.
///
/// Full binding and particle validation happens during asset loading.
///
/// # Errors
///
/// Returns an I/O error if a directory or directory entry cannot be read.
/// Unreadable individual XML files are counted and skipped.
pub fn discover_vanilla_models(install_dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let models_dir = install_dir
        .join("media")
        .join("packages")
        .join("vanilla")
        .join("models");
    eprintln!(
        "[discovery] Scanning RWR model directory {}",
        models_dir.display()
    );
    let mut files = Vec::new();
    let mut pending = vec![models_dir];
    let (
        mut xml_count,
        mut mesh_count,
        mut other_count,
        mut other_root,
        mut no_skeleton,
        mut unreadable,
    ) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|error| {
            eprintln!(
                "[discovery] ERROR: Cannot read model directory {}: {error}",
                dir.display()
            );
            error
        })?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("mesh"))
            {
                mesh_count += 1;
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
            {
                xml_count += 1;
                if let Ok(xml) = std::fs::read_to_string(&path) {
                    let root = crate::parsing::xml_root_tag(&xml);
                    if root.as_deref() != Some("model") {
                        other_root += 1;
                    } else if !xml.contains("<skeleton") || !xml.contains("<stick") {
                        no_skeleton += 1;
                    } else {
                        files.push(path);
                    }
                } else {
                    unreadable += 1;
                }
            } else {
                other_count += 1;
            }
        }
    }
    files.sort();
    eprintln!(
        "[discovery] Model scan: {} candidates; skipped: {other_root} XML with non-model roots, {no_skeleton} models without skeleton sticks, {unreadable} unreadable XML, {mesh_count} .mesh files, {other_count} other files (scanned {xml_count} XML total)",
        files.len()
    );
    Ok(files)
}

/// Searches the vanilla package for `soldier_animations.xml`.
///
/// Returns `None` if traversal fails or the file is missing.
pub fn find_soldier_animations(install_dir: &Path) -> Option<PathBuf> {
    try_find_soldier_animations(install_dir).ok().flatten()
}

pub(crate) fn try_find_soldier_animations(install_dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let root = install_dir.join("media").join("packages").join("vanilla");
    eprintln!(
        "[discovery] Searching {} for soldier_animations.xml",
        root.display()
    );
    let mut pending = vec![root];
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir).inspect_err(|error| {
            eprintln!(
                "[discovery] ERROR: Cannot read animation search directory {}: {error}",
                dir.display()
            );
        })?;
        for entry in entries {
            let path = entry
                .inspect_err(|error| {
                    eprintln!(
                        "[discovery] ERROR: Cannot read an entry under {}: {error}",
                        dir.display()
                    );
                })?
                .path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("soldier_animations.xml"))
            {
                eprintln!(
                    "[discovery] Found soldier animation XML at {}",
                    path.display()
                );
                return Ok(Some(path));
            }
        }
    }
    eprintln!(
        "[discovery] ERROR: soldier_animations.xml was not found under {}",
        install_dir.display()
    );
    Ok(None)
}
