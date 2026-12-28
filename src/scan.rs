//! Finds projects and the scripts inside them.
use std::path::Path;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use ignore::{WalkBuilder, WalkState};

use crate::config::{Config, ProjectSettings, Root, Skip};
use crate::paths;

/// Bigger files are data or bundles, not scripts.
const MAX_SIZE: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub name: String,
    pub root: String,
    /// Only files directly in the folder: scripts that lie next to the projects of a root.
    pub is_flat: bool,
}

#[derive(Debug, Clone)]
pub struct Found {
    /// Path relative to the project root.
    pub inside: String,
    pub mtime: i64,
    pub size: i64,
}

/// The project a path belongs to; the deepest root wins.
pub fn project_of(config: &Config, path: &str) -> Option<Project> {
    let root = deepest_root(config, path)?;
    if root.project.is_some() || paths::key(path) == paths::key(&root.path) {
        return Some(whole(root));
    }
    match paths::inside(path, &root.path)?.split_once('/') {
        Some((name, _)) => Some(child(root, name)),
        None if Path::new(path).is_dir() => Some(child(root, paths::file_name(path))),
        None => Some(whole(root)),
    }
}

/// The same file in the main copy of the repository when the path lies in a linked git worktree. Temporary worktrees of an
/// agent are not in the settings, the project they come from is.
pub fn in_main_copy(path: &str) -> String {
    let main = Path::new(path).ancestors().find_map(|dir| {
        let link = std::fs::read_to_string(dir.join(".git")).ok()?; // a folder in the main copy, a file in a worktree
        let target = paths::absolute(link.trim().strip_prefix("gitdir:")?.trim(), dir);
        let (main, _) = target.split_once("/.git/worktrees/")?;
        let inside = paths::inside(path, &paths::normal(&dir.to_string_lossy())).unwrap_or_default();
        Some(format!("{main}/{inside}").trim_end_matches('/').to_string())
    });
    main.unwrap_or_else(|| path.to_string())
}

fn deepest_root<'a>(config: &'a Config, path: &str) -> Option<&'a Root> {
    let holds = |root: &&Root| paths::key(path) == paths::key(&root.path) || paths::inside(path, &root.path).is_some();
    config.roots.iter().filter(holds).max_by_key(|root| root.path.len())
}

fn whole(root: &Root) -> Project {
    let name = root.project.clone().unwrap_or_else(|| paths::file_name(&root.path).to_string());
    Project { name, root: root.path.clone(), is_flat: root.project.is_none() }
}

fn child(root: &Root, name: &str) -> Project {
    Project { name: name.to_string(), root: format!("{}/{name}", root.path), is_flat: false }
}

/// All projects of all roots. A missing root is an error: silently losing its scripts would look like "nothing found".
pub fn projects(config: &Config) -> Result<Vec<Project>> {
    let skip = config.skip(&ProjectSettings::default())?;
    let mut out = Vec::new();
    for root in &config.roots {
        out.push(whole(root));
        let entries = std::fs::read_dir(&root.path).with_context(|| format!("cannot read root {}", root.path))?;
        if root.project.is_some() {
            continue;
        }
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            let project = child(root, &name);
            if is_dir && !skip.dir(&name) && !is_root(config, &project.root) {
                out.push(project);
            }
        }
    }
    Ok(out)
}

fn is_root(config: &Config, path: &str) -> bool {
    config.roots.iter().any(|root| paths::key(&root.path) == paths::key(path))
}

/// Scripts of a project. Nested git repositories are somebody else's code and are skipped.
pub fn scripts(config: &Config, project: &Project, skip: &Skip) -> Result<Vec<Found>> {
    let found = Mutex::new(Vec::new());
    let depth = if project.is_flat { Some(1) } else { None };
    let base = Path::new(&project.root);
    std::thread::scope(|_| {
        let walker = WalkBuilder::new(base).standard_filters(false).follow_links(false).max_depth(depth).build_parallel();
        walker.run(|| {
            Box::new(|entry| {
                let Ok(entry) = entry else { return WalkState::Continue }; // a folder without access rights
                if entry.depth() == 0 {
                    return WalkState::Continue;
                }
                let full = paths::normal(&entry.path().to_string_lossy());
                let Some(inside) = paths::inside(&full, &project.root) else { return WalkState::Continue };
                let Some(kind) = entry.file_type() else { return WalkState::Continue };
                if kind.is_dir() {
                    let is_foreign = skip.dir(inside) || is_root(config, &full) || entry.path().join(".git").exists();
                    return if is_foreign { WalkState::Skip } else { WalkState::Continue };
                }
                if kind.is_file()
                    && config.is_script(inside)
                    && let Some(script) = entry.metadata().ok().and_then(|m| describe(inside, &m))
                {
                    found.lock().expect("walker thread panicked").push(script);
                }
                WalkState::Continue
            })
        });
    });
    let mut found = found.into_inner().expect("walker thread panicked");
    found.sort_by(|a, b| a.inside.cmp(&b.inside));
    Ok(found)
}

/// One file by its path; `None` when it is gone, empty or too big.
pub fn script(project: &Project, inside: &str) -> Option<Found> {
    let metadata = std::fs::metadata(format!("{}/{inside}", project.root)).ok()?;
    describe(inside, &metadata)
}

fn describe(inside: &str, metadata: &std::fs::Metadata) -> Option<Found> {
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_SIZE {
        return None;
    }
    let mtime = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    Some(Found { inside: inside.to_string(), mtime: (mtime / 1_000_000) as i64, size: metadata.len() as i64 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[&str]) -> (tempfile::TempDir, Config) {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x = 1\n").unwrap();
        }
        let config = Config::parse(&format!("[[roots]]\npath = '{}'\n", dir.path().display())).unwrap();
        (dir, config)
    }

    #[test]
    fn projects_are_children_of_a_root_and_loose_files_belong_to_the_root() {
        let (_dir, config) = tree(&["app/run.py", "site/a.js", "loose.sh"]);
        let mut names: Vec<_> = projects(&config).unwrap().into_iter().filter(|p| !p.is_flat).map(|p| p.name).collect();
        names.sort();
        assert_eq!(names, ["app", "site"]);
        let root = &config.roots[0].path;
        assert_eq!(project_of(&config, &format!("{root}/app/run.py")).unwrap().name, "app");
        assert!(project_of(&config, &format!("{root}/loose.sh")).unwrap().is_flat);
        assert_eq!(project_of(&config, "/somewhere/else.py"), None);
    }

    #[test]
    fn noise_clones_and_other_files_are_not_scripts() {
        let (_dir, config) =
            tree(&["app/run.py", "app/node_modules/x.js", "app/clone/.git/HEAD", "app/clone/b.py", "app/notes.md", "app/.hidden/c.py"]);
        let project = project_of(&config, &format!("{}/app/run.py", config.roots[0].path)).unwrap();
        let skip = config.skip(&ProjectSettings::default()).unwrap();
        let found: Vec<_> = scripts(&config, &project, &skip).unwrap().into_iter().map(|f| f.inside).collect();
        assert_eq!(found, [".hidden/c.py", "run.py"]);
    }

    #[test]
    fn missing_root_is_an_error() {
        let config = Config::parse("[[roots]]\npath = '/no/such/folder'\n").unwrap();
        assert!(projects(&config).is_err());
    }
}
