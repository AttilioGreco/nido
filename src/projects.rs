use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const CONFIG: &str = ".workspacerc.toml";

#[derive(Clone, Debug, PartialEq)]
pub enum Layout {
    Leaf(String),
    Split {
        axis: String,
        ratio: f32,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub argv: Vec<String>,
    pub terminal: bool,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub dir: PathBuf,
    pub name: String,
    pub layout: Layout,
    pub windows: BTreeMap<String, Window>,
    digest: String,
}

impl Project {
    /// True only while both the canonical directory and exact config bytes match the approval.
    pub fn trusted(&self) -> bool {
        let Ok(dir) = self.dir.canonicalize() else {
            return false;
        };
        if dir != self.dir {
            return false;
        }
        let Ok(bytes) = std::fs::read(dir.join(CONFIG)) else {
            return false;
        };
        if fingerprint(&dir, &bytes) != self.digest {
            return false;
        }
        let Some(approval) = approval_path(&dir) else {
            return false;
        };
        std::fs::read_to_string(approval)
            .map(|s| s == fingerprint(&dir, &bytes))
            .unwrap_or(false)
    }
}

#[derive(Deserialize)]
struct Config {
    project: ProjectConfig,
    windows: BTreeMap<String, WindowConfig>,
    layout: RawLayout,
}
#[derive(Deserialize)]
struct ProjectConfig {
    name: String,
}
#[derive(Deserialize)]
struct WindowConfig {
    #[serde(default)]
    argv: Vec<String>,
    #[serde(default)]
    terminal: bool,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum RawLayout {
    Leaf(String),
    Split {
        axis: String,
        ratio: f32,
        first: Box<RawLayout>,
        second: Box<RawLayout>,
    },
}

fn convert_layout(
    raw: &RawLayout,
    windows: &BTreeMap<String, Window>,
    used: &mut BTreeSet<String>,
) -> Result<Layout, String> {
    match raw {
        RawLayout::Leaf(name) => {
            if !windows.contains_key(name) {
                return Err(format!("layout references unknown window {name:?}"));
            }
            if !used.insert(name.clone()) {
                return Err(format!("layout references window {name:?} more than once"));
            }
            Ok(Layout::Leaf(name.clone()))
        }
        RawLayout::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            if axis != "x" && axis != "y" {
                return Err("layout axis must be 'x' or 'y'".into());
            }
            if !ratio.is_finite() || *ratio <= 0.0 || *ratio >= 1.0 {
                return Err("layout ratio must be between 0 and 1".into());
            }
            Ok(Layout::Split {
                axis: axis.clone(),
                ratio: *ratio,
                first: Box::new(convert_layout(first, windows, used)?),
                second: Box::new(convert_layout(second, windows, used)?),
            })
        }
    }
}

pub fn parse(dir: &Path) -> Result<Project, String> {
    let canonical = dir.canonicalize().map_err(|e| e.to_string())?;
    let bytes = std::fs::read(canonical.join(CONFIG)).map_err(|e| e.to_string())?;
    let cfg: Config = toml::from_str(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if cfg.project.name.trim().is_empty() {
        return Err("project name cannot be empty".into());
    }
    if cfg.windows.is_empty() {
        return Err("project must define at least one window".into());
    }
    let windows: BTreeMap<_, _> = cfg
        .windows
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                Window {
                    argv: v.argv,
                    terminal: v.terminal,
                },
            )
        })
        .collect();
    for (name, window) in &windows {
        if name.trim().is_empty() {
            return Err("window name cannot be empty".into());
        }
        if window.argv.is_empty() && !window.terminal {
            return Err(format!("window {name:?} needs argv or terminal=true"));
        }
        if window.argv.iter().any(|arg| arg.is_empty()) {
            return Err(format!("window {name:?} has an empty argument"));
        }
    }
    let mut used = BTreeSet::new();
    let layout = convert_layout(&cfg.layout, &windows, &mut used)?;
    if used.len() != windows.len() {
        return Err("every window must appear in the layout".into());
    }
    Ok(Project {
        dir: canonical.clone(),
        name: cfg.project.name,
        layout,
        windows,
        digest: fingerprint(&canonical, &bytes),
    })
}

fn fingerprint(dir: &Path, bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(dir.as_os_str().as_encoded_bytes());
    h.update([0]);
    h.update(bytes);
    format!("{:x}", h.finalize())
}
fn approval_path(dir: &Path) -> Option<PathBuf> {
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(root.join("nido/approved").join(fingerprint(dir, b"path")))
}

/// Recursively discover valid project files under NIDO_PROJECTS_DIRS (colon separated),
/// falling back to the user's home directory. Scanning only reads and parses configuration.
pub fn discover() -> Vec<Project> {
    let roots: Vec<PathBuf> = std::env::var_os("NIDO_PROJECTS_DIRS")
        .map(|v| std::env::split_paths(&v).collect::<Vec<PathBuf>>())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| {
                    let home = PathBuf::from(h);
                    ["Develop", "Develop_tmp", "Work"]
                        .iter()
                        .map(|name| home.join(name))
                        .collect::<Vec<PathBuf>>()
                })
                .unwrap_or_default()
        });
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for root in roots {
        scan(&root, 0, &mut seen, &mut out);
    }
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.dir.cmp(&b.dir))
    });
    out
}
fn scan(path: &Path, depth: usize, seen: &mut BTreeSet<PathBuf>, out: &mut Vec<Project>) {
    if depth > 3 {
        return;
    }
    if std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
    {
        return;
    }
    let Ok(canonical) = path.canonicalize() else {
        return;
    };
    if !seen.insert(canonical.clone()) {
        return;
    }
    if canonical.join(CONFIG).is_file() {
        if let Ok(p) = parse(&canonical) {
            out.push(p);
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(canonical) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if entry
            .file_type()
            .map(|t| t.is_dir() && !t.is_symlink())
            .unwrap_or(false)
        {
            scan(&p, depth + 1, seen, out);
        }
    }
}

/// Approve the current exact file contents for this canonical project path.
pub fn allow(dir: &Path) -> Result<(), String> {
    let project = parse(dir)?;
    let path = approval_path(&project.dir).ok_or("HOME or XDG_CONFIG_HOME is not set")?;
    std::fs::create_dir_all(path.parent().ok_or("invalid approval path")?)
        .map_err(|e| e.to_string())?;
    std::fs::write(path, project.digest).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "nido-project-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join(CONFIG), "[project]\nname='demo'\n[windows.editor]\nargv=['nvim','.']\nterminal=true\n[windows.shell]\nterminal=true\n[layout]\naxis='x'\nratio=0.6\nfirst='editor'\nsecond='shell'\n").unwrap();
        p
    }
    #[test]
    fn parses_layout_and_detects_changes() {
        let p = fixture();
        let project = parse(&p).unwrap();
        assert_eq!(project.name, "demo");
        assert!(matches!(project.layout, Layout::Split { .. }));
        std::fs::write(p.join(CONFIG), "broken").unwrap();
        assert!(parse(&p).is_err());
        let _ = std::fs::remove_dir_all(p);
    }
    #[test]
    fn rejects_bad_ratio_and_references() {
        let p = fixture();
        std::fs::write(p.join(CONFIG), "[project]\nname='x'\n[windows.a]\n[layout]\naxis='x'\nratio=1.0\nfirst='a'\nsecond='missing'\n").unwrap();
        assert!(parse(&p).is_err());
        let _ = std::fs::remove_dir_all(p);
    }
}
