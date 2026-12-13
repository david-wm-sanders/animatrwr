use bevy::prelude::*;
use std::path::{Path, PathBuf};

const RWR_APP_ID: &str = "270150";

pub fn find_rwr_install_path(override_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = override_path {
        if path.is_dir() {
            eprintln!(
                "[discovery] Using manually configured RWR install directory: {}",
                path.display()
            );
            return Some(path.to_path_buf());
        }
        eprintln!(
            "[discovery] ERROR: --rwr-dir path does not exist or is not a directory: {}",
            path.display()
        );
        return None;
    }
    #[cfg(windows)]
    {
        return find_windows_steam_game();
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn find_windows_steam_game() -> Option<PathBuf> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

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
    let steam_path = PathBuf::from(steam_path);
    eprintln!(
        "[discovery] Steam installation found at {}",
        steam_path.display()
    );
    let library_file = steam_path.join("steamapps/libraryfolders.vdf");
    let library_text = std::fs::read_to_string(&library_file)
        .map_err(|error| {
            eprintln!(
                "[discovery] ERROR: Could not read Steam library list {}: {error}",
                library_file.display()
            )
        })
        .ok()?;
    let mut libraries = vec![steam_path];
    libraries.extend(library_paths(&library_text).into_iter().map(PathBuf::from));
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
            let path = library.join("steamapps/common").join(install_dir);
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
        .filter_map(|pair| (pair[0] == key).then(|| pair[1].clone()))
        .collect()
}

#[cfg(windows)]
fn library_paths(text: &str) -> Vec<String> {
    tokenize_vdf(text)
        .windows(2)
        .filter_map(|pair| {
            (pair[0] == "path" || pair[0].parse::<u32>().is_ok()).then(|| pair[1].clone())
        })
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

pub fn discover_vanilla_models(install_dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let models_dir = install_dir.join("media/packages/vanilla/models");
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
                    let root = xml_root_tag(&xml);
                    if root != Some("model") {
                        other_root += 1;
                        eprintln!(
                            "[discovery] Skipping {}: XML root is {:?}, expected <model>",
                            path.display(),
                            root
                        );
                    } else if !xml.contains("<skeleton") || !xml.contains("<stick") {
                        no_skeleton += 1;
                        eprintln!("[discovery] Skipping {}: model has no non-empty <skeleton> with <stick> entries", path.display());
                    } else {
                        eprintln!("[discovery] Candidate character model: {}", path.display());
                        files.push(path);
                    }
                } else {
                    unreadable += 1;
                    eprintln!(
                        "[discovery] ERROR: Could not read XML candidate {}",
                        path.display()
                    );
                }
            } else {
                other_count += 1;
            }
        }
    }
    files.sort();
    eprintln!("[discovery] Model scan summary: {xml_count} XML files, {mesh_count} .mesh files ignored, {other_count} other files ignored, {} model candidates with skeleton sticks, {other_root} other XML roots, {no_skeleton} models without skeleton sticks, {unreadable} unreadable files", files.len());
    Ok(files)
}

fn xml_root_tag(xml: &str) -> Option<&str> {
    xml.trim_start_matches('\u{feff}')
        .split('<')
        .skip(1)
        .find_map(|part| {
            let part = part.trim_start();
            if part.is_empty() || part.starts_with(['?', '!', '/']) {
                return None;
            }
            let name = part.split([' ', '\t', '\r', '\n', '>']).next()?;
            (!name.is_empty()).then_some(name)
        })
}

pub fn find_soldier_animations(install_dir: &Path) -> Option<PathBuf> {
    let root = install_dir.join("media/packages/vanilla");
    eprintln!(
        "[discovery] Searching {} for soldier_animations.xml",
        root.display()
    );
    let mut pending = vec![root];
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir)
            .map_err(|error| {
                eprintln!(
                    "[discovery] ERROR: Cannot read animation search directory {}: {error}",
                    dir.display()
                );
                error
            })
            .ok()?;
        for entry in entries {
            let path = entry
                .map_err(|error| {
                    eprintln!(
                        "[discovery] ERROR: Cannot read an entry under {}: {error}",
                        dir.display()
                    );
                    error
                })
                .ok()?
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
                return Some(path);
            }
        }
    }
    eprintln!(
        "[discovery] ERROR: soldier_animations.xml was not found under {}",
        install_dir.display()
    );
    None
}
