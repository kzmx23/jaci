//! What the commands print. Answers are short: they go into the context of an agent.
use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Result, bail};
use serde_json::json;

use crate::config::{Config, ProjectSettings};
use crate::scan::{self, Project};
use crate::search;
use crate::store::{Script, Store};
use crate::text::{query_terms, shorten};
use crate::{paths, update};

const ABOUT: usize = 200;
const USAGE: usize = 90;

pub struct Scope {
    pub all: bool,
    pub project: Option<String>,
}

/// An answer to a question: scripts with different names, best first.
pub struct Answer {
    pub project: Option<Project>,
    pub scripts: Vec<(Script, usize)>,
}

pub fn here() -> Result<PathBuf> {
    Ok(std::env::current_dir()?)
}

/// Searches one project or, when the current folder is in no project, all of them.
pub fn answer(store: &Store, config: &Config, question: &str, scope: &Scope, limit: usize) -> Result<Answer> {
    let folder = paths::absolute(scope.project.as_deref().unwrap_or("."), &here()?);
    let project = if scope.all { None } else { scan::project_of(config, &scan::in_main_copy(&folder)) };
    if project.is_none() && scope.project.is_some() {
        bail!("{folder} is in no project of config.toml");
    }
    let settings = project.as_ref().map(|p| ProjectSettings::load(&p.root)).transpose()?.unwrap_or_default();
    let terms = query_terms(question, &settings.synonyms);
    if terms.is_empty() {
        bail!("the question has no words to search for");
    }
    let ids = project.as_ref().map(|p| with_shared(store, config, p)).transpose()?;
    let hits = search::rank(store, ids.as_deref(), &terms)?;
    // Equal names are versions of one script: show the newest of those that match equally well.
    let mut order: Vec<Script> = Vec::new();
    let mut scores: Vec<f64> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    for hit in hits.iter().take(limit * 12) {
        let script = store.script(hit.id)?;
        match place.get(&script.name.to_lowercase()) {
            Some(&at) if hit.score > scores[at] * 0.95 && script.mtime > order[at].mtime => order[at] = script,
            Some(_) => {}
            None => {
                place.insert(script.name.to_lowercase(), order.len());
                scores.push(hit.score);
                order.push(script);
            }
        }
    }
    let mut scripts = Vec::new();
    for script in order.into_iter().take(limit) {
        let others = store.scripts_named(Some(script.project_id), &script.name)?.len() - 1;
        scripts.push((script, others));
    }
    Ok(Answer { project, scripts })
}

/// Ids of a project and of the shared tools.
pub fn with_shared(store: &Store, config: &Config, project: &Project) -> Result<Vec<i64>> {
    let mut ids: Vec<i64> = store.project_id(project)?.into_iter().collect();
    for root in config.roots.iter().filter(|r| r.shared) {
        ids.extend(scan::project_of(config, &root.path).map(|p| store.project_id(&p)).transpose()?.flatten());
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

pub fn search(question: &str, scope: &Scope, limit: usize, as_json: bool) -> Result<()> {
    let config = Config::load()?;
    let mut store = Store::open()?;
    let warning = refresh(&mut store, &config)?;
    let answer = answer(&store, &config, question, scope, limit)?;
    if as_json {
        let rows: Vec<_> = answer
            .scripts
            .iter()
            .map(|(s, others)| {
                json!({
                    "path": s.path(), "inside": s.inside, "project": s.project, "about": s.about(), "usage": s.usage,
                    "session": s.note.session, "task": s.note.task, "same_name": others,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    if let Some(warning) = warning {
        println!("{warning}");
    }
    if answer.scripts.is_empty() {
        let place = answer.project.as_ref().map_or("any project", |p| p.name.as_str());
        println!(
            "Nothing found in {place}. Use other words{}.",
            if answer.project.is_some() { " or --all to search every project" } else { "" }
        );
        return Ok(());
    }
    for (script, others) in &answer.scripts {
        println!("{}", line(script, *others, answer.project.as_ref().is_none_or(|p| p.root != script.root)));
    }
    let more = if answer.project.is_some() { "; --all searches every project" } else { "" };
    println!("Details: jaci show <path>{more}");
    Ok(())
}

pub fn line(script: &Script, others: usize, is_full_path: bool) -> String {
    let path = if is_full_path { script.path() } else { script.inside.clone() };
    let about = if script.about().is_empty() { "no description" } else { script.about() };
    let copies = if others > 0 { format!(" (+{others} with this name)") } else { String::new() };
    let mut out = format!("- {path}{copies} - {}", shorten(about, ABOUT));
    let shown: String = about.chars().take(ABOUT - 10).collect();
    if !script.usage.is_empty() && !shown.contains(&script.usage) {
        out += &format!("\n  run: {}", shorten(&script.usage, USAGE));
    }
    out
}

/// Starts a background refresh of an old index; fills an empty one at once. Returns a line to show, if something is wrong.
pub fn refresh(store: &mut Store, config: &Config) -> Result<Option<String>> {
    let last = store.fact(update::LAST_UPDATE)?.and_then(|v| v.parse::<i64>().ok());
    let Some(last) = last else {
        update::update(store, config, None)?;
        return Ok(None);
    };
    if update::now() - last > config.stale_minutes as i64 * 60 {
        update::in_background()?;
    }
    let error = store.fact(update::LAST_ERROR)?.filter(|e| !e.is_empty());
    Ok(error.map(|e| format!("Warning: the last index update failed, results may be old: {e}")))
}

pub fn show(script: &str) -> Result<()> {
    let config = Config::load()?;
    let store = Store::open()?;
    let path = paths::absolute(script, &here()?);
    let home = scan::in_main_copy(&path);
    let project = scan::project_of(&config, &home);
    let mut found = Vec::new();
    // A path from an answer is relative to the project, not to the current folder.
    let current = scan::project_of(&config, &scan::in_main_copy(&paths::absolute(".", &here()?)));
    for (project, inside) in [
        project.as_ref().and_then(|p| Some((p, paths::inside(&home, &p.root)?.to_string()))),
        current.as_ref().map(|p| (p, paths::normal(script))),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(id) = store.project_id(project)? {
            found.extend(store.script_at(id, &inside)?);
        }
        if !found.is_empty() {
            break;
        }
    }
    if found.is_empty() {
        let id = current.as_ref().map(|p| store.project_id(p)).transpose()?.flatten();
        found = store.scripts_named(id, paths::file_name(&paths::normal(script)))?;
        if found.is_empty() {
            found = store.scripts_named(None, paths::file_name(&paths::normal(script)))?;
        }
    }
    let Some(script) = found.first() else { bail!("{script} is not in the index; jaci update <path> adds new files") };
    print!("{}", card(&store, script)?);
    if found.len() > 1 {
        println!("Same name: {}", found[1..].iter().take(8).map(Script::path).collect::<Vec<_>>().join(", "));
    }
    Ok(())
}

fn card(store: &Store, script: &Script) -> Result<String> {
    let copies = store.copies(script)?;
    let note = &script.note;
    let rows = [
        ("Script", script.path()),
        ("About", script.description.clone()),
        ("Run", script.usage.clone()),
        ("Purpose", note.purpose.clone()),
        ("Task", note.task.clone()),
        ("Session", note.session.clone()),
        ("Functions", shorten(&script.functions, 600)),
        ("Copies", copies.iter().take(8).cloned().collect::<Vec<_>>().join(", ")),
        ("Changed", format!("{}, {} bytes", date(script.mtime / 1000), script.size)),
    ];
    Ok(rows.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}: {v}\n")).collect())
}

pub fn update(path: Option<&str>, is_quiet: bool) -> Result<()> {
    let config = Config::load()?;
    let mut store = Store::open()?;
    let started = std::time::Instant::now();
    let project = match path {
        Some(path) => {
            let path = paths::absolute(path, &here()?);
            let Some(project) = scan::project_of(&config, &path) else { bail!("{path} is in no project of config.toml") };
            Some(project)
        }
        None => None,
    };
    let changes = update::update(&mut store, &config, project.as_ref())?;
    if !is_quiet {
        match changes {
            Some(c) => println!("{} scripts, {} read, {} removed, {:.1} s", c.scripts, c.read, c.removed, started.elapsed().as_secs_f64()),
            None => println!("Another update is running."),
        }
    }
    Ok(())
}

/// Calendar date (UTC) of a Unix time in seconds.
pub fn date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date(0), "1970-01-01");
        assert_eq!(super::date(951_782_400), "2000-02-29");
        assert_eq!(super::date(1_798_156_800), "2026-12-25");
    }
}
