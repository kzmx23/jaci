//! Control questions: is the right script among the first five answers?
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::config::{Config, ProjectSettings};
use crate::store::Store;
use crate::view::{Scope, answer, here, with_shared};
use crate::{hook, paths, scan};

#[derive(Deserialize)]
struct Question {
    question: String,
    /// File names, any of which is a right answer.
    expected: Vec<String>,
}

pub fn run(file: &Path, project: Option<String>) -> Result<()> {
    let text = std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))?;
    let questions: Vec<Question> = serde_json::from_str(&text).with_context(|| format!("in {}", file.display()))?;
    let config = Config::load()?;
    let store = Store::open()?;
    let scope = Scope { all: false, project };
    let (mut first, mut five) = (0, 0);
    let started = Instant::now();
    let mut misses = Vec::new();
    for q in &questions {
        let names: Vec<String> = answer(&store, &config, &q.question, &scope, 5)?.scripts.into_iter().map(|(s, _)| s.name).collect();
        first += usize::from(names.first().is_some_and(|n| q.expected.contains(n)));
        if names.iter().any(|n| q.expected.contains(n)) {
            five += 1;
        } else {
            misses.push(format!("MISS {} -> {} (expected {})", q.question, names.join(", "), q.expected.join(" or ")));
        }
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0 / questions.len().max(1) as f64;
    println!("{}", misses.join("\n"));
    println!("first {first}, top five {five} of {}, {ms:.1} ms per question", questions.len());
    Ok(())
}

/// Replays the history of a project: which of its scripts would the write hook have stopped when they were new?
pub fn stops(project: Option<String>, sample: usize) -> Result<()> {
    let config = Config::load()?;
    let store = Store::open()?;
    let folder = paths::absolute(project.as_deref().unwrap_or("."), &here()?);
    let project = scan::project_of(&config, &folder).with_context(|| format!("{folder} is in no project of config.toml"))?;
    let settings = ProjectSettings::load(&project.root)?;
    let own = store.project_id(&project)?.with_context(|| format!("{} is not indexed", project.name))?;
    anyhow::ensure!(with_shared(&store, &config, &project)?.contains(&own));
    let mut ids: Vec<i64> = store.originals(Some(&[own]))?.into_iter().collect();
    ids.sort_unstable();
    let step = (ids.len() / sample.max(1)).max(1);
    let (mut seen, mut by_text, mut by_purpose) = (0, 0, 0);
    let started = Instant::now();
    for id in ids.into_iter().step_by(step) {
        let script = store.script(id)?;
        let Ok(content) = std::fs::read_to_string(script.path()) else { continue };
        seen += 1;
        let similar = hook::similar(&store, &config, &settings, &project, &script.inside, &content, Some(&script))?;
        let Some(best) = similar.first() else { continue };
        let is_text = best.content >= best.purpose;
        by_text += usize::from(is_text);
        by_purpose += usize::from(!is_text);
        println!(
            "{} text {:.2} purpose {:.2}\n    {}\n    {}\n    {}",
            script.inside,
            best.content,
            best.purpose,
            best.script.inside,
            crate::text::shorten(script.about(), 170),
            crate::text::shorten(best.script.about(), 170)
        );
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0 / seen.max(1) as f64;
    println!("stopped {} of {seen}: same text {by_text}, same purpose {by_purpose}; {ms:.1} ms per script", by_text + by_purpose);
    Ok(())
}
