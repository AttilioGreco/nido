//! XDG desktop application discovery and launching.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub detail: String,
    desktop_file: PathBuf,
}

impl App {
    /// Ask GIO to launch this desktop entry. GIO interprets its Exec field,
    /// including quoting and field codes, so paths and arguments stay intact.
    pub fn launch(&self) -> Result<(), String> {
        let status = Command::new("gio")
            .arg("launch")
            .arg(&self.desktop_file)
            .status()
            .map_err(|e| format!("could not run gio launch: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("gio launch failed with {status}"))
        }
    }
}

/// Discover visible applications from the user's XDG application directories.
/// Higher-precedence directories (XDG_DATA_HOME, then XDG_DATA_DIRS) win by
/// desktop-file ID, including Hidden entries which mask system entries.
pub fn discover() -> Vec<App> {
    let mut roots = Vec::new();
    if let Some(home) = env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
        roots.push(PathBuf::from(home).join("applications"));
    } else if let Some(home) = env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".local/share/applications"));
    }
    let dirs = env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for dir in dirs.split(':').filter(|s| !s.is_empty()) {
        roots.push(Path::new(dir).join("applications"));
    }

    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for root in roots {
        let mut files = Vec::new();
        collect_desktop_files(&root, &root, &mut files);
        files.sort();
        for path in files {
            let id = desktop_id(&root, &path);
            if !seen.insert(id) {
                continue;
            }
            if let Some(app) = read_app(path) {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.name.cmp(&b.name))
    });
    apps
}

fn collect_desktop_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && !path.is_symlink() {
            collect_desktop_files(root, &path, out);
        } else if path.extension().is_some_and(|ext| ext == "desktop") {
            out.push(path);
        }
    }
    let _ = root;
}

fn desktop_id(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('/', "-")
}

fn read_app(path: PathBuf) -> Option<App> {
    let text = fs::read_to_string(&path).ok()?;
    let mut in_entry = false;
    let mut name = None;
    let mut comment = None;
    let mut kind = None;
    let mut hidden = false;
    let mut no_display = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "Name" => name = Some(value.to_string()),
            "Comment" => comment = Some(value.to_string()),
            "Type" => kind = Some(value),
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if kind != Some("Application") || hidden || no_display {
        return None;
    }
    let name = name.filter(|s| !s.trim().is_empty())?;
    Some(App {
        detail: comment.filter(|s| !s.trim().is_empty()).unwrap_or_default(),
        name,
        desktop_file: path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_id_flattens_nested_path() {
        assert_eq!(
            desktop_id(Path::new("/apps"), Path::new("/apps/vendor/tool.desktop")),
            "vendor-tool.desktop"
        );
    }

    #[test]
    fn parses_application_and_filters_hidden_entries() {
        let base = env::temp_dir().join(format!("nido-app-test-{}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        let visible = base.join("visible.desktop");
        fs::write(
            &visible,
            "[Desktop Entry]\nType=Application\nName=Editor\nComment=Text editor\nExec=editor\n",
        )
        .unwrap();
        let app = read_app(visible.clone()).unwrap();
        assert_eq!(app.name, "Editor");
        assert_eq!(app.detail, "Text editor");
        fs::write(
            &visible,
            "[Desktop Entry]\nType=Application\nName=Editor\nHidden=true\n",
        )
        .unwrap();
        assert!(read_app(visible).is_none());
        let _ = fs::remove_dir_all(base);
    }
}
