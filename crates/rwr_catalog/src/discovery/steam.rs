//! The two quoted `KeyValues` layouts used by Steam's library and app manifests.
use super::{child, local_root, quoted_path};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(windows)]
pub(super) fn primary() -> Option<PathBuf> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Valve\\Steam")
        .ok()?;
    let path: String = key.get_value("SteamPath").ok()?;
    Some(path.into())
}

#[cfg(not(windows))]
pub(super) fn primary() -> Option<PathBuf> {
    None
}

fn read(root: &Path, relative: &str) -> Option<String> {
    let path = child(root, relative).ok()?;
    fs::read_to_string(&path)
        .map_err(|e| eprintln!("[discovery] {}: {e}", quoted_path(&path)))
        .ok()
}

pub(super) fn libraries(primary: &Path) -> Vec<PathBuf> {
    let Ok(primary) = local_root(primary) else {
        return vec![];
    };
    let mut roots = vec![primary.clone()];
    if let Some(text) = read(&primary, "steamapps/libraryfolders.vdf") {
        for path in library_paths(&text) {
            let path = Path::new(&path);
            if path.is_absolute()
                && let Ok(root) = local_root(path)
                && !roots.contains(&root)
            {
                roots.push(root);
            }
        }
    }
    eprintln!(
        "[discovery] Checking {} Steam library folders for RWR app 270150",
        roots.len()
    );
    roots
}

pub(super) fn installation(libraries: &[PathBuf]) -> Option<PathBuf> {
    libraries.iter().find_map(|root| {
        let text = read(root, "steamapps/appmanifest_270150.acf")?;
        let mut install = None;
        visit_values(&text, |keys, value| {
            if let [section, key] = keys
                && section.eq_ignore_ascii_case("AppState")
                && key.eq_ignore_ascii_case("installdir")
            {
                install = Some(value);
            }
        })?;
        let dir = install?;
        if dir.is_empty() || dir.contains(['/', '\\', ':']) || matches!(dir.as_str(), "." | "..") {
            eprintln!("[discovery] Invalid installdir under {}", quoted_path(root));
            return None;
        }
        let path = child(root, &format!("steamapps/common/{dir}")).ok()?;
        path.is_dir().then_some(path)
    })
}

fn library_paths(text: &str) -> Vec<String> {
    let mut paths = vec![];
    let valid = visit_values(text, |keys, value| {
        let [section, index, rest @ ..] = keys else {
            return;
        };
        if section.eq_ignore_ascii_case("libraryfolders")
            && super::decimal(index)
            && (rest.is_empty() || matches!(rest, [key] if key.eq_ignore_ascii_case("path")))
        {
            paths.push(value);
        }
    });
    if valid.is_none() {
        eprintln!("[discovery] Invalid libraryfolders.vdf, using primary library only");
        paths.clear();
    }
    paths
}

// Keep the parent keys so nested "apps" IDs and byte counts cannot become paths.
fn visit_values(text: &str, mut visit: impl FnMut(&[String], String)) -> Option<()> {
    let mut keys = Vec::new();
    let mut expecting_value = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                let mut token = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' if matches!(chars.peek(), Some('\\' | '"')) => {
                            token.push(chars.next()?);
                        }
                        c => token.push(c),
                    }
                }
                if expecting_value {
                    visit(&keys, token);
                    keys.pop();
                } else {
                    keys.push(token);
                }
                expecting_value = !expecting_value;
            }
            '{' if expecting_value => expecting_value = false,
            '}' if !expecting_value => {
                keys.pop()?;
            }
            '/' if chars.next() == Some('/') => {
                chars.by_ref().find(|&c| c == '\n');
            }
            c if c.is_whitespace() => {}
            _ => return None,
        }
    }
    keys.is_empty().then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_library_entries_are_paths() {
        let input = r#""LibraryFolders" {
            "1" "D:\\Legacy Steam"
            // "ignored" "value"
            "2" { "path" "E:\\Other" "apps" { "270150" "54321" "path" "ignore" } }
            "contentstatsid" "1234"
        }"#;
        assert_eq!(library_paths(input), [r"D:\Legacy Steam", r"E:\Other"]);
        assert!(library_paths(&input[..input.len() - 1]).is_empty());
    }
}
