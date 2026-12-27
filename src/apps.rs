//! Installed programs, from their .desktop files.
use std::{collections::BTreeMap, fs, path::PathBuf};

/// (name, command), sorted by name.
pub fn installed() -> Vec<(String, String)> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let user = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map_or(home.join(".local/share"), PathBuf::from);
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or("/usr/local/share:/usr/share".into());
    let mut by_id = BTreeMap::new();
    // The first directory wins, as in the desktop specification.
    for dir in std::iter::once(user).chain(system.split(':').map(PathBuf::from)) {
        for e in fs::read_dir(dir.join("applications")).into_iter().flatten().flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            if id.ends_with(".desktop") && !by_id.contains_key(&id) {
                let entry = fs::read_to_string(e.path()).ok().and_then(|t| visible_name(&t));
                by_id.insert(id, entry);
            }
        }
    }
    let mut list: Vec<_> = by_id
        .into_iter()
        .filter_map(|(id, name)| Some((name?, format!("gtk-launch '{}'", id.replace('\'', "'\\''")))))
        .collect();
    list.sort_by_key(|x| x.0.to_lowercase());
    list
}

fn visible_name(text: &str) -> Option<String> {
    let main = text.split("[Desktop Entry]").nth(1)?.split("\n[").next()?;
    let get = |key: &str| main.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('=')).map(str::trim);
    if get("Type") != Some("Application") || get("NoDisplay") == Some("true") || get("Hidden") == Some("true") {
        return None;
    }
    get("Name").map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entries() {
        let e = "[Desktop Entry]\nType=Application\nName[pt_BR]=Nada\nName=Files\n[Desktop Action x]\nName=Other\nNoDisplay=true\n";
        assert_eq!(visible_name(e).as_deref(), Some("Files"));
        assert_eq!(visible_name(&e.replace("Name=Files", "Name=Files\nNoDisplay=true")), None);
    }
}
