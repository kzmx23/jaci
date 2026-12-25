//! One spelling for every path: absolute, forward slashes, upper-case drive letter.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Normal spelling of an absolute path. Understands `\\?\` prefixes and Git Bash paths (`/c/dir`).
pub fn normal(path: &str) -> String {
    let mut text = path.trim_start_matches(r"\\?\").replace('\\', "/");
    let bytes = text.as_bytes();
    if cfg!(windows) && bytes.len() > 2 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b'/' {
        text = format!("{}:{}", &text[1..2], &text[2..]);
    }
    if text.as_bytes().get(1) == Some(&b':') {
        text[..1].make_ascii_uppercase();
    }
    while text.len() > 3 && text.ends_with('/') {
        text.pop();
    }
    text
}

/// Absolute normal path; a relative one is taken from `base`.
pub fn absolute(path: &str, base: &Path) -> String {
    let text = normal(path);
    if text.as_bytes().get(1) == Some(&b':') || text.starts_with('/') {
        return text;
    }
    let mut parts: Vec<String> = normal(&base.to_string_lossy()).split('/').map(str::to_string).collect();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            name => parts.push(name.to_string()),
        }
    }
    parts.join("/")
}

/// Key for comparing paths: file names are case-insensitive on Windows.
pub fn key(path: &str) -> String {
    if cfg!(windows) { path.to_lowercase() } else { path.to_string() }
}

/// `path` relative to `root`, or `None` when it lies elsewhere.
pub fn inside<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    let head = path.get(..root.len())?;
    if key(head) != key(root) {
        return None;
    }
    path[root.len()..].strip_prefix('/')
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Lower-case extension without the dot; empty when there is none.
pub fn extension(path: &str) -> String {
    let name = file_name(path);
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map_or(String::new(), |(_, ext)| ext.to_ascii_lowercase())
}

fn base_dir(own: &str, windows: &str, unix: &str, unix_default: &str) -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os(own) {
        return Ok(PathBuf::from(dir));
    }
    let variable = if cfg!(windows) { windows } else { unix };
    if let Some(dir) = std::env::var_os(variable) {
        return Ok(PathBuf::from(dir).join("jaci"));
    }
    let home = std::env::var_os("HOME").with_context(|| format!("neither {variable} nor HOME is set"))?;
    Ok(PathBuf::from(home).join(unix_default).join("jaci"))
}

/// Where `config.toml` lives; `JACI_CONFIG_DIR` overrides it.
pub fn config_dir() -> Result<PathBuf> {
    base_dir("JACI_CONFIG_DIR", "APPDATA", "XDG_CONFIG_HOME", ".config")
}

/// Where the index lives; `JACI_DATA_DIR` overrides it.
pub fn data_dir() -> Result<PathBuf> {
    base_dir("JACI_DATA_DIR", "LOCALAPPDATA", "XDG_DATA_HOME", ".local/share")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_are_resolved_from_the_base() {
        let base = if cfg!(windows) { Path::new("c:\\work\\app") } else { Path::new("/work/app") };
        let root = if cfg!(windows) { "C:/work" } else { "/work" };
        assert_eq!(absolute("tools/../run.py", base), format!("{root}/app/run.py"));
        assert_eq!(absolute("./a.sh", base), format!("{root}/app/a.sh"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_spellings_meet() {
        assert_eq!(normal(r"\\?\c:\Data\x.py"), "C:/Data/x.py");
        assert_eq!(normal("/c/Data/x.py"), "C:/Data/x.py");
        assert_eq!(inside("C:/Data/x.py", "c:/data"), Some("x.py"));
    }

    #[test]
    fn inside_needs_a_whole_component() {
        assert_eq!(inside("/a/bc/d", "/a/b"), None);
        assert_eq!(inside("/a/b/d", "/a/b"), Some("d"));
    }

    #[test]
    fn extensions() {
        assert_eq!(extension("/a/Run.PS1"), "ps1");
        assert_eq!(extension("/a/.env"), "");
    }
}
