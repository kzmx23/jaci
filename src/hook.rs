//! Claude Code hooks. A new script is written only after a recent search in the same session and only when none does the job yet;
//! after a write, put the file into the index. A failure of the check never blocks the write.
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::{Config, ProjectSettings};
use crate::scan::{self, Project};
use crate::store::{Decision, HEAD_WORDS, Script, Store};
use crate::text::{first_words, query_terms, words};
use crate::{extract, paths, search, sketch, update, view};

/// Share of common word sequences at which two scripts are the same work.
const SAME_CONTENT: f64 = 0.5;
/// Share of the new description that an existing script already covers.
const SAME_PURPOSE: f64 = 0.85;
/// Shorter descriptions are too vague to compare.
const MIN_TERMS: usize = 5;
/// Shorter texts are stubs: cheaper to write than to look for.
const MIN_WORDS: usize = 40;
const SHOWN: usize = 3;
const MIN_REASON: usize = 10;

#[derive(Deserialize)]
struct Event {
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    tool_input: Input,
}

#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    file_path: String,
    content: Option<String>,
    #[serde(default)]
    command: String,
}

/// An existing script that is close to the new one.
#[derive(Debug)]
pub struct Similar {
    pub script: Script,
    pub content: f64,
    pub purpose: f64,
}

pub fn pre_write() -> Result<()> {
    answer("write check skipped", |event| check(&event))
}

pub fn post_write() -> Result<()> {
    answer("index not refreshed", |event| {
        let config = Config::load()?;
        let mut store = Store::open()?;
        let path = paths::absolute(&event.tool_input.file_path, Path::new(&event.cwd));
        update::update_file(&mut store, &config, &path)?;
        view::refresh(&mut store, &config)?;
        Ok(None)
    })
}

/// Remembers that the agent has searched in this session.
pub fn post_shell() -> Result<()> {
    answer("search not noticed", |event| {
        if is_search(&event.tool_input.command) {
            if event.session_id.is_empty() {
                bail!("the event has no session_id");
            }
            Store::open()?.add_search(&event.session_id, update::now())?;
        }
        Ok(None)
    })
}

/// Claude Code names its session to the commands it runs: a session whose settings have no `post-shell` yet is known this way.
pub fn remember_search() -> Result<()> {
    match std::env::var("CLAUDE_CODE_SESSION_ID") {
        Ok(session) if !session.is_empty() => Store::open()?.add_search(&session, update::now()),
        _ => Ok(()),
    }
}

/// `jaci search` as a command: by a full path, after another command, after `NAME=value` or an option such as `-c`,
/// but not as words of `echo`.
fn is_search(command: &str) -> bool {
    let plain = command.replace(['"', '\''], "").replace('\\', "/").to_lowercase();
    plain.split([';', '&', '|', '(', '{', '\n']).any(|part| {
        let words: Vec<&str> = part.split_whitespace().collect();
        words.windows(2).enumerate().any(|(at, pair)| {
            let starts = at == 0 || words[at - 1].contains('=') || words[at - 1].starts_with('-');
            starts && matches!(paths::file_name(pair[0]), "jaci" | "jaci.exe") && pair[1] == "search"
        })
    })
}

/// Reads the event, prints the decision. An error becomes a visible message instead of a blocked tool.
fn answer(what: &str, act: impl FnOnce(Event) -> Result<Option<Value>>) -> Result<()> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let result = serde_json::from_str(&text).context("unexpected hook input").and_then(act);
    match result {
        Ok(Some(value)) => println!("{value}"),
        Ok(None) => {}
        Err(error) => println!("{}", json!({ "systemMessage": format!("jaci: {what}: {error:#}") })),
    }
    Ok(())
}

fn check(event: &Event) -> Result<Option<Value>> {
    let Some(content) = &event.tool_input.content else { return Ok(None) };
    let config = Config::load()?;
    let path = paths::absolute(&event.tool_input.file_path, Path::new(&event.cwd));
    let home = scan::in_main_copy(&path);
    let Some(project) = scan::project_of(&config, &home) else { return Ok(None) };
    let Some(inside) = paths::inside(&home, &project.root) else { return Ok(None) };
    let settings = ProjectSettings::load(&project.root)?;
    if !config.is_script(inside) || config.skip(&settings)?.file(inside) || Path::new(&path).exists() {
        return Ok(None);
    }
    if is_test(inside) || has_older_version(&path) || words(content).len() < MIN_WORDS {
        return Ok(None);
    }
    let store = Store::open()?;
    if store.fact(update::LAST_UPDATE)?.is_none() {
        bail!("the index is empty, run `jaci update`");
    }
    let similar = similar(&store, &config, &settings, &project, inside, content, None)?;
    if similar.is_empty() && event.session_id.is_empty() {
        bail!("the event has no session_id, a search cannot be checked");
    }
    if similar.is_empty() && searched(&store, &config, &event.session_id)? {
        return Ok(None);
    }
    let names: Vec<String> = similar.iter().map(|s| s.script.path()).collect();
    let decision = Decision {
        at: update::now(),
        session: event.session_id.clone(),
        path: path.clone(),
        similar: names.join("\n"),
        draft: String::new(),
    };
    let id = store.add_decision(&decision)?;
    let draft = format!("{}/{id}_{}.draft", config.drafts, paths::file_name(inside));
    let full = Path::new(&project.root).join(&draft);
    std::fs::create_dir_all(full.parent().context("no folder for drafts")?)?;
    let saved = paths::normal(&full.to_string_lossy()); // the agent works in a worktree, the draft is in the main copy
    std::fs::write(&full, content).with_context(|| format!("cannot save the draft {}", full.display()))?;
    store.set_draft(id, &draft)?;
    Ok(Some(json!({ "hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": reason(id, inside, if home == path { &draft } else { &saved }, &project, &similar, config.search_hours),
    }})))
}

/// One search does not cover the next task: a session can live for weeks.
fn searched(store: &Store, config: &Config, session: &str) -> Result<bool> {
    store.has_searched(session, update::now() - config.search_hours as i64 * 3600)
}

fn reason(id: i64, inside: &str, draft: &str, project: &Project, similar: &[Similar], hours: u64) -> String {
    if similar.is_empty() {
        return format!(
            "jaci stopped the write of {inside}: no search for existing scripts in this session in the last {hours} h.\n\
             Run: jaci search 'what the script does'. Then run a found script, add an option to it, or import from it. Your text is saved in {draft}.\n\
             If none of them fits, put your text in place without sending it again: jaci keep {id} --reason \"what the found scripts cannot do\""
        );
    }
    let mut out = format!("jaci stopped the write of {inside}: a script for this job already exists.\n");
    for s in similar {
        let why = if s.content >= SAME_CONTENT {
            format!("{:.0}% same text", s.content * 100.0)
        } else {
            format!("{:.0}% same purpose", s.purpose * 100.0)
        };
        out += &format!("{} [{why}]\n", view::line(&s.script, 0, s.script.root != project.root));
    }
    out + &format!(
        "Read it, then run it, add an option to it, or import from it. Your text is saved in {draft}.\n\
         If none of them fits, put your text in place without sending it again: jaci keep {id} --reason \"what the found scripts cannot do\""
    )
}

/// Tests repeat each other by nature.
fn is_test(inside: &str) -> bool {
    let name = paths::file_name(inside).to_lowercase();
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
    let in_folder = inside.split('/').rev().skip(1).any(|dir| matches!(dir, "test" | "tests" | "__tests__" | "spec"));
    in_folder || stem.starts_with("test_") || [".test", ".spec", "_test"].iter().any(|end| stem.ends_with(end))
}

/// The next version of a file from the same folder: `v1.1_report.py` after `v1.0_report.py`, `load_v2.py` after `load.py`.
fn has_older_version(path: &str) -> bool {
    let Some((folder, name)) = path.rsplit_once('/') else { return false };
    let base = without_version(name);
    let Ok(entries) = std::fs::read_dir(folder) else { return false };
    entries.flatten().any(|e| without_version(&e.file_name().to_string_lossy()) == base)
}

fn without_version(name: &str) -> String {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let is_version = |part: &str| {
        let digits = part.strip_prefix(['v', 'V']).unwrap_or("");
        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    let parts: Vec<&str> = stem.split(['_', '-', ' ']).filter(|p| !is_version(p)).collect();
    format!("{}.{extension}", parts.join("_")).to_lowercase()
}

/// Existing scripts that do the same job, closest first. `past` limits them to scripts older than a known one: it replays
/// the moment when that script was written.
pub fn similar(
    store: &Store,
    config: &Config,
    settings: &ProjectSettings,
    project: &Project,
    inside: &str,
    content: &str,
    past: Option<&Script>,
) -> Result<Vec<Similar>> {
    let ids = view::with_shared(store, config, project)?;
    let own = sketch::of(content);
    let mut near: std::collections::HashMap<i64, (f64, f64)> = std::collections::HashMap::new();
    store.each_sketch(&ids, |id, bytes| {
        let share = sketch::similarity(&own, &sketch::from_bytes(bytes));
        if share >= SAME_CONTENT {
            near.entry(id).or_default().0 = share;
        }
    })?;
    let meta = extract::extract(&paths::extension(inside), content);
    let terms = query_terms(first_words(purpose_of(&meta), HEAD_WORDS), &settings.synonyms);
    if terms.len() >= MIN_TERMS {
        for (id, share) in search::coverage(store, &ids, &terms)? {
            if share >= SAME_PURPOSE {
                near.entry(id).or_default().1 = share;
            }
        }
    }
    let mut out = Vec::new();
    for (id, (content, purpose)) in near {
        let script = store.script(id)?;
        if past.is_none_or(|p| p.id != id && script.mtime < p.mtime) {
            out.push(Similar { script, content, purpose });
        }
    }
    out.sort_by(|a, b| b.content.max(b.purpose).total_cmp(&a.content.max(a.purpose)).then(b.script.mtime.cmp(&a.script.mtime)));
    out.truncate(SHOWN);
    Ok(out)
}

/// The description up to its "how to run" part: commands look alike in unrelated scripts.
fn purpose_of(meta: &extract::Meta) -> &str {
    let end = if meta.usage.is_empty() { None } else { meta.description.find(&meta.usage) };
    end.map_or(meta.description.as_str(), |at| &meta.description[..at])
}

/// Puts the text of a stopped write in place and records why.
pub fn keep(id: i64, reason: &str) -> Result<()> {
    if reason.trim().chars().count() < MIN_REASON {
        bail!("say in --reason what the found scripts cannot do");
    }
    let config = Config::load()?;
    let mut store = Store::open()?;
    let Some(decision) = store.decision(id)? else { bail!("no stopped write number {id}") };
    if !searched(&store, &config, &decision.session)? {
        bail!("search first: jaci search 'what the script does'");
    }
    let project =
        scan::project_of(&config, &scan::in_main_copy(&decision.path)).context("the project of this script is no longer in config.toml")?;
    let draft = format!("{}/{}", project.root, decision.draft);
    let target = Path::new(&decision.path);
    if target.exists() {
        let rest = if Path::new(&draft).exists() { format!("; the draft is in {draft}") } else { String::new() };
        bail!("{} already exists{rest}", decision.path);
    }
    let text = std::fs::read(&draft).with_context(|| format!("cannot read the draft {draft}"))?;
    std::fs::create_dir_all(target.parent().context("no target folder")?)?;
    std::fs::write(target, text).with_context(|| format!("cannot write {}", decision.path))?;
    store.set_reason(id, reason.trim())?;
    update::update_file(&mut store, &config, &decision.path)?;
    std::fs::remove_file(&draft).with_context(|| format!("cannot remove the draft {draft}"))?;
    println!("Written: {}", decision.path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_is_recognised_in_any_command() {
        for command in [
            "jaci search x",
            "cd a && jaci search x",
            "(jaci.exe search x)",
            r"& 'C:\Users\me\.cargo\bin\jaci.exe' search x",
            "a;jaci search x",
        ] {
            assert!(is_search(command), "{command}");
        }
        for command in ["bash -lc 'jaci search x'", "X=1 jaci search x", "a && b; jaci search x"] {
            assert!(is_search(command), "{command}");
        }
        for command in ["echo jaci search x", "jaci show search", "grep search jaci.md", "jaci --help", "jaci", ""] {
            assert!(!is_search(command), "{command}");
        }
    }

    #[test]
    fn versions_of_one_file() {
        assert_eq!(without_version("v1.2_03_Report.py"), without_version("v1.10_03_Report.py"));
        assert_eq!(without_version("load_v2.py"), without_version("load.py"));
        assert_ne!(without_version("load.py"), without_version("load.sh"));
        assert_ne!(without_version("video.py"), without_version("audio.py"));
    }

    #[test]
    fn purpose_leaves_out_the_command() {
        let meta = extract::extract("py", "\"\"\"Cuts a picture into tiles for a closer look. Usage: python tiles.py in.png 4 4\"\"\"");
        assert_eq!(purpose_of(&meta), "Cuts a picture into tiles for a closer look. Usage: ");
        let meta = extract::extract("sh", "# Usage: bash run.sh the_whole_nightly_import today\n");
        assert_eq!(purpose_of(&meta), "Usage: ");
    }

    #[test]
    fn tests_are_recognised() {
        assert!(is_test("tests/load.py") && is_test("a/test_load.py") && is_test("a/load.test.ts"));
        assert!(!is_test("a/latest.py") && !is_test("contest/load.py"));
    }
}
