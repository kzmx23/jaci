//! Is everything in place? Every line says what was looked at.
use anyhow::Result;

use crate::config::Config;
use crate::store::Store;
use crate::{paths, update};

pub fn run() -> Result<()> {
    println!("jaci {} {}", env!("CARGO_PKG_VERSION"), std::env::current_exe()?.display());
    println!("config: {}", paths::config_dir()?.join("config.toml").display());
    let config = Config::load()?;
    for root in &config.roots {
        let state = if std::path::Path::new(&root.path).is_dir() { "ok" } else { "MISSING" };
        println!("root: {} {state}", root.path);
    }
    let file = Store::file()?;
    let store = Store::open()?;
    let size = std::fs::metadata(&file)?.len() / 1_000_000;
    let count = |sql: &str| store.db.query_row(sql, [], |r| r.get::<_, i64>(0));
    println!(
        "index: {} ({size} MB), {} projects, {} scripts, {} unique, {} of them without a description",
        file.display(),
        count("SELECT count(*) FROM projects")?,
        count("SELECT count(*) FROM files")?,
        count("SELECT count(*) FROM files WHERE original = 1")?,
        count("SELECT count(*) FROM files WHERE original = 1 AND description = '' AND purpose = ''")?,
    );
    match store.fact(update::LAST_UPDATE)?.and_then(|v| v.parse::<i64>().ok()) {
        Some(at) => println!("last full update: {} min ago", (update::now() - at) / 60),
        None => println!("last full update: NEVER, run `jaci update`"),
    }
    if let Some(error) = store.fact(update::LAST_ERROR)?.filter(|e| !e.is_empty()) {
        println!("last update FAILED: {error}");
    }
    let mut unresolved: Vec<_> = update::unresolved(&store)?.into_iter().collect();
    unresolved.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (project, names) in unresolved {
        println!("registry of {project}: {names} names match no script or several");
    }
    println!(
        "stopped writes: {}, kept with a reason: {}",
        count("SELECT count(*) FROM decisions")?,
        count("SELECT count(*) FROM decisions WHERE reason <> ''")?,
    );
    println!("{}", hooks());
    Ok(())
}

fn hooks() -> String {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
    let path = std::path::Path::new(&home).join(".claude").join("settings.json");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let state = |name: &str| if text.contains(name) { "on" } else { "OFF" };
    let events = ["pre-write", "post-write", "post-shell"].map(|name| format!("{name} {}", state(name)));
    format!("hooks in {}: {}", path.display(), events.join(", "))
}
