//! Markdown registries: tables whose first cell names scripts and whose last cell says what they are for.
//!
//! `| file | session | task | purpose |`. The first cell may hold several names, a folder followed by bare names,
//! `{a,b}` alternatives, `*` and `…`. A folder without names describes everything inside it.
use std::collections::HashMap;

use globset::GlobBuilder;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    pub session: String,
    pub task: String,
    pub purpose: String,
}

#[derive(Debug, Default)]
pub struct Notes {
    /// Script path inside the project -> its note.
    pub by_path: HashMap<String, Note>,
    /// Names in tables that match no script or several scripts.
    pub unresolved: Vec<String>,
}

/// Reads the registries of one project. `scripts` are paths relative to the project root.
pub fn read(texts: &[String], scripts: &[&str], is_script: impl Fn(&str) -> bool) -> Notes {
    let mut by_name: HashMap<&str, Vec<&str>> = HashMap::new();
    for path in scripts {
        by_name.entry(crate::paths::file_name(path)).or_default().push(path);
    }
    let mut notes = Notes::default();
    let mut folders: Vec<(String, Note)> = Vec::new();
    for line in texts.iter().flat_map(|t| t.lines()) {
        let Some((files, note)) = row(line) else { continue };
        let names = tokens(&files);
        let has_scripts = names.iter().any(|n| is_script(n));
        let mut folder = String::new();
        for name in names {
            if let Some(dir) = name.strip_suffix('/') {
                folder = dir.to_string();
                if !has_scripts {
                    folders.push((format!("{dir}/"), note.clone()));
                }
            } else if is_script(&name) {
                if let Some((dir, _)) = name.rsplit_once('/') {
                    folder = dir.to_string();
                }
                let found = resolve(&name, &folder, &by_name, scripts);
                if found.is_empty() {
                    notes.unresolved.push(name);
                }
                for path in found {
                    let slot = notes.by_path.entry(path.to_string()).or_default();
                    if slot.purpose.len() < note.purpose.len() {
                        *slot = note.clone();
                    }
                }
            }
        }
    }
    for (folder, note) in folders {
        for path in scripts.iter().filter(|p| p.starts_with(&folder)) {
            notes.by_path.entry(path.to_string()).or_insert_with(|| note.clone());
        }
    }
    notes
}

fn row(line: &str) -> Option<(String, Note)> {
    let line = line.trim();
    if !line.starts_with('|') || line.starts_with("|-") || line.starts_with("| -") || line.starts_with("|:") {
        return None;
    }
    let line = line.replace("\\|", "\u{1}");
    let cells: Vec<String> = line.trim_matches('|').split('|').map(|c| c.trim().replace('\u{1}', "|")).collect();
    if cells.len() < 3 {
        return None;
    }
    let task = if cells.len() > 3 { cells[2].clone() } else { String::new() };
    let note = Note { session: cells[1].clone(), task, purpose: cells.last()?.clone() };
    Some((cells[0].clone(), note))
}

/// File and folder names of a cell, with `{a,b}` expanded.
fn tokens(cell: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut token = String::new();
    let mut depth = 0;
    for c in cell.chars().chain([' ']) {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ => {}
        }
        let is_edge = c.is_whitespace() || "`|()[];«»\"".contains(c) || (c == ',' && depth == 0);
        if !is_edge {
            token.push(c);
            continue;
        }
        let name = token.trim_end_matches(['.', ':']).trim_start_matches("./").replace('\\', "/");
        token.clear();
        depth = 0;
        if !name.is_empty() {
            expand(&name, &mut out);
        }
    }
    out
}

fn expand(name: &str, out: &mut Vec<String>) {
    let braces = name.find('{').and_then(|open| name[open..].find('}').map(|close| (open, open + close)));
    let Some((open, close)) = braces else {
        out.push(name.to_string());
        return;
    };
    for part in name[open + 1..close].split(',') {
        expand(&format!("{}{}{}", &name[..open], part.trim(), &name[close + 1..]), out);
    }
}

fn resolve<'a>(name: &str, folder: &str, by_name: &HashMap<&str, Vec<&'a str>>, scripts: &[&'a str]) -> Vec<&'a str> {
    let full = if name.contains('/') || folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") };
    if full.contains(['*', '…']) || full.contains("...") {
        let pattern = full.replace("...", "*").replace('…', "*");
        let Ok(glob) = GlobBuilder::new(&format!("{{,**/}}{pattern}")).build() else { return Vec::new() };
        let matcher = glob.compile_matcher();
        return scripts.iter().filter(|p| matcher.is_match(p)).copied().collect();
    }
    let candidates = by_name.get(crate::paths::file_name(name)).map(Vec::as_slice).unwrap_or_default();
    if let Some(exact) = candidates.iter().find(|p| **p == full) {
        return vec![exact];
    }
    let suffix = format!("/{full}");
    let found: Vec<&str> = candidates.iter().filter(|p| p.ends_with(&suffix)).copied().collect();
    let is_bare = !full.contains('/');
    if is_bare && found.len() > 1 { Vec::new() } else { found }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPTS: &[&str] =
        &["tools/load.py", "tools/save.py", "jobs/load.py", "jobs/night/clean_1.sh", "jobs/night/clean_2.sh", "lib/a.js"];

    fn notes(table: &str) -> Notes {
        read(&[table.to_string()], SCRIPTS, |n| n.ends_with(".py") || n.ends_with(".sh") || n.ends_with(".js"))
    }

    fn purpose<'a>(notes: &'a Notes, path: &str) -> &'a str {
        notes.by_path.get(path).map_or("", |n| &n.purpose)
    }

    #[test]
    fn one_script_per_row_with_escaped_pipe() {
        let n = notes("| File | Session | Task | Purpose |\n|---|---|---|---|\n| `tools/load.py` | s1 | import | Loads `a\\|b` files |\n");
        assert_eq!(n.by_path["tools/load.py"], Note { session: "s1".into(), task: "import".into(), purpose: "Loads `a|b` files".into() });
        assert_eq!(n.by_path.len(), 1);
    }

    #[test]
    fn folder_context_carries_over_bare_names() {
        let n = notes("| `tools/`: `load.py`, `save.py` | s | t | Import and export |");
        assert_eq!(purpose(&n, "tools/load.py"), "Import and export");
        assert_eq!(purpose(&n, "tools/save.py"), "Import and export");
        assert_eq!(purpose(&n, "jobs/load.py"), "");
    }

    #[test]
    fn braces_and_wildcards() {
        let n = notes("| `tools/{load,save}.py` | s | t | Pair |\n| `jobs/night/clean_*.sh` | s | t | Cleaning |");
        assert_eq!(purpose(&n, "tools/save.py"), "Pair");
        assert_eq!(purpose(&n, "jobs/night/clean_2.sh"), "Cleaning");
    }

    #[test]
    fn folder_alone_describes_its_scripts_but_does_not_override() {
        let n = notes("| `jobs/` | s | t | Scheduled jobs |\n| `jobs/load.py` | s | t | Load |");
        assert_eq!(purpose(&n, "jobs/night/clean_1.sh"), "Scheduled jobs");
        assert_eq!(purpose(&n, "jobs/load.py"), "Load");
    }

    #[test]
    fn ambiguous_and_missing_names_are_reported() {
        let n = notes("| `load.py` | s | t | Which one? |\n| `gone.py` | s | t | Deleted |");
        assert!(n.by_path.is_empty());
        assert_eq!(n.unresolved, ["load.py", "gone.py"]);
    }
}
