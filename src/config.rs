//! Settings: `config.toml` of the user and `.jaci.toml` of a project.
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Deserialize;

use crate::paths;

/// Directories that never hold scripts written by the user.
const NOISE: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    "site-packages",
    "*.dist-info",
    "*venv*",
    "worktrees",
    "target",
    "dist",
    "build",
    "vendor",
    ".next",
    ".cache",
    ".tox",
    ".mypy_cache",
    ".pytest_cache",
    "bower_components",
    "old",
];
const EXTENSIONS: &[&str] = &["py", "sh", "ps1", "psm1", "js", "mjs", "cjs", "ts", "bat", "cmd", "sql"];

pub const EXAMPLE: &str = r#"# Folders with projects: every direct child of a root is a project.
[[roots]]
path = "C:/work/projects"

# A root with a name is one project as a whole.
# `shared` adds its scripts to the answers of every project.
# [[roots]]
# path = "C:/work/tools"
# project = "tools"
# shared = true

# Markdown tables that describe scripts: | file | session | task | purpose |
# registry = ["docs/scripts.md"]

# Extra directories to skip, by name or by path inside a project.
# exclude = ["archive", "vendor-*"]

# Where the write hook keeps the text of a stopped script, inside the project.
# drafts = ".jaci/drafts"
"#;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub roots: Vec<Root>,
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Markdown registries of a project, globs relative to its root.
    #[serde(default)]
    pub registry: Vec<String>,
    #[serde(default = "default_extensions")]
    pub extensions: Vec<String>,
    /// `search` refreshes an index older than this in the background.
    #[serde(default = "default_stale_minutes")]
    pub stale_minutes: u64,
    /// A search opens the way for new scripts for this long: a session can live for weeks.
    #[serde(default = "default_search_hours")]
    pub search_hours: u64,
    /// Folder inside a project for the text of stopped writes.
    #[serde(default = "default_drafts")]
    pub drafts: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Root {
    pub path: String,
    /// The whole root is one project with this name.
    pub project: Option<String>,
    /// Common tools: searched together with every project.
    #[serde(default)]
    pub shared: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ProjectSettings {
    pub exclude: Vec<String>,
    /// Beginning of a question word -> beginnings of words that mean the same in descriptions.
    pub synonyms: BTreeMap<String, Vec<String>>,
}

fn default_extensions() -> Vec<String> {
    EXTENSIONS.iter().map(ToString::to_string).collect()
}

fn default_stale_minutes() -> u64 {
    60
}

fn default_search_hours() -> u64 {
    4
}

fn default_drafts() -> String {
    ".jaci/drafts".to_string()
}

impl Config {
    pub fn load() -> Result<Config> {
        let path = paths::config_dir()?.join("config.toml");
        if !path.is_file() {
            bail!("no config file {}. Create it, for example:\n\n{EXAMPLE}", path.display());
        }
        let text = std::fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        Config::parse(&text).with_context(|| format!("in {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Config> {
        let mut config: Config = toml::from_str(text)?;
        if config.roots.is_empty() {
            bail!("`roots` is empty: nothing to index");
        }
        for root in &mut config.roots {
            root.path = paths::normal(&root.path);
        }
        Ok(config)
    }

    pub fn is_script(&self, path: &str) -> bool {
        let extension = paths::extension(path);
        self.extensions.contains(&extension) && !path.ends_with(".d.ts") && !path.ends_with(".min.js")
    }

    /// Everything to skip in a project: built-in noise, the user's list and the project's own list.
    pub fn skip(&self, settings: &ProjectSettings) -> Result<Skip> {
        let mut builder = GlobSetBuilder::new();
        let own = self.exclude.iter().chain(&settings.exclude).map(String::as_str);
        for pattern in NOISE.iter().copied().chain(own) {
            builder.add(Glob::new(pattern).with_context(|| format!("bad exclude pattern {pattern:?}"))?);
        }
        Ok(Skip(builder.build()?))
    }
}

impl ProjectSettings {
    pub fn load(root: &str) -> Result<ProjectSettings> {
        let path = Path::new(root).join(".jaci.toml");
        if !path.is_file() {
            return Ok(ProjectSettings::default());
        }
        let text = std::fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("in {}", path.display()))
    }
}

pub struct Skip(GlobSet);

impl Skip {
    /// Is the directory `inside` (a path relative to the project) skipped by its name or by its path?
    pub fn dir(&self, inside: &str) -> bool {
        self.0.is_match(paths::file_name(inside)) || self.0.is_match(inside)
    }

    /// Does any directory above the file match?
    pub fn file(&self, inside: &str) -> bool {
        inside.match_indices('/').any(|(at, _)| self.dir(&inside[..at]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_is_valid_and_roots_are_normalised() {
        assert_eq!(Config::parse(EXAMPLE).unwrap().roots.len(), 1);
        let config = Config::parse("[[roots]]\npath = 'c:\\work\\'\n").unwrap();
        assert_eq!(config.roots[0].path, "C:/work");
        assert_eq!(config.stale_minutes, 60);
        assert_eq!(config.search_hours, 4);
    }

    #[test]
    fn unknown_keys_and_empty_roots_are_errors() {
        assert!(Config::parse("roots = []").is_err());
        assert!(Config::parse("[[roots]]\npath = 'x'\nprojekt = 'y'\n").is_err());
    }

    #[test]
    fn skip_by_name_by_path_and_by_parent() {
        let config = Config::parse("exclude = ['copies-*', 'data/raw']\n[[roots]]\npath = 'x'\n").unwrap();
        let skip = config.skip(&ProjectSettings::default()).unwrap();
        assert!(skip.dir("a/node_modules") && skip.dir("a/copies-2") && skip.dir("data/raw"));
        assert!(!skip.dir("data") && !skip.dir("raw"));
        assert!(skip.file("a/old/run.py") && !skip.file("a/older/run.py"));
    }

    #[test]
    fn scripts_by_extension() {
        let config = Config::parse("[[roots]]\npath = 'x'\n").unwrap();
        assert!(config.is_script("/a/Load.PY") && config.is_script("/a/x.ts"));
        assert!(!config.is_script("/a/x.d.ts") && !config.is_script("/a/notes.md") && !config.is_script("/a/lib.min.js"));
    }
}
