//! Brings the index in line with the disk.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use globset::Glob;
use rusqlite::TransactionBehavior;
use xxhash_rust::xxh3::xxh3_64;

use crate::config::{Config, ProjectSettings};
use crate::registry::{self, Notes};
use crate::scan::{self, Found, Project};
use crate::sketch;
use crate::store::{Parsed, Store};
use crate::{extract, paths};

pub const LAST_UPDATE: &str = "last_update";
pub const LAST_ERROR: &str = "last_error";

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Changes {
    pub scripts: usize,
    pub read: usize,
    pub removed: usize,
}

/// Refreshes every project, or only those that hold `only`. Returns `None` when another process is already updating.
pub fn update(store: &mut Store, config: &Config, only: Option<&Project>) -> Result<Option<Changes>> {
    let lock_path = paths::data_dir()?.join("update.lock");
    let lock = std::fs::File::create(&lock_path).with_context(|| format!("cannot create {}", lock_path.display()))?;
    if lock.try_lock().is_err() {
        return Ok(None);
    }
    let result = run(store, config, only);
    if only.is_none() {
        match &result {
            Ok(_) => {
                store.set_fact(LAST_UPDATE, &now().to_string())?;
                store.set_fact(LAST_ERROR, "")?;
            }
            Err(error) => store.set_fact(LAST_ERROR, &format!("{error:#}"))?,
        }
    }
    result.map(Some)
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn run(store: &mut Store, config: &Config, only: Option<&Project>) -> Result<Changes> {
    let projects = match only {
        Some(project) => vec![project.clone()],
        None => scan::projects(config)?,
    };
    let mut total = Changes::default();
    let mut alive = HashSet::new();
    for project in &projects {
        let (id, changes) = update_project(store, config, project).with_context(|| format!("project {}", project.root))?;
        alive.extend(id);
        total.scripts += changes.scripts;
        total.read += changes.read;
        total.removed += changes.removed;
    }
    if only.is_none() {
        let tx = store.db.unchecked_transaction()?;
        store.keep_projects(&alive)?;
        tx.commit()?;
    }
    Ok(total)
}

/// Returns no id for a project without scripts: such folders are not stored.
fn update_project(store: &mut Store, config: &Config, project: &Project) -> Result<(Option<i64>, Changes)> {
    let settings = ProjectSettings::load(&project.root)?;
    let skip = config.skip(&settings)?;
    let found = scan::scripts(config, project, &skip)?;
    let old_id = store.project_id(project)?;
    if found.is_empty() {
        return Ok((None, Changes::default()));
    }
    let known = old_id.map(|id| store.known(id)).transpose()?.unwrap_or_default();
    let is_same = |f: &&Found| known.get(&paths::key(&f.inside)).is_some_and(|k| k.mtime == f.mtime && k.size == f.size);
    let fresh: Vec<&Found> = found.iter().filter(|f| !is_same(f)).collect();
    let parsed = parse_all(&project.root, &fresh);
    let names: Vec<&str> = found.iter().map(|f| f.inside.as_str()).collect();
    let notes = read_notes(config, project, &names)?;

    let present: HashSet<String> = found.iter().map(|f| paths::key(&f.inside)).collect();
    let gone: Vec<i64> = known.iter().filter(|(key, _)| !present.contains(*key)).map(|(_, k)| k.id).collect();
    let tx = store.db.unchecked_transaction()?;
    let id = store.add_project(project)?;
    for file in &gone {
        store.remove(*file)?;
    }
    let mut touched = HashSet::new();
    for file in &parsed {
        touched.insert(store.put(id, file)?);
    }
    touched.extend(store.set_notes(id, &notes.by_path, &notes.unresolved)?);
    touched.extend(store.pick_originals(id)?);
    store.refresh_search(&touched)?;
    tx.commit()?;
    Ok((Some(id), Changes { scripts: found.len(), read: parsed.len(), removed: gone.len() }))
}

/// Re-reads one script after an edit; a registry file refreshes the notes of its project.
pub fn update_file(store: &mut Store, config: &Config, path: &str) -> Result<()> {
    let Some(project) = scan::project_of(config, path) else { return Ok(()) };
    let Some(inside) = paths::inside(path, &project.root) else { return Ok(()) };
    if is_registry(config, inside)? {
        return update(store, config, Some(&project)).map(drop);
    }
    let skip = config.skip(&ProjectSettings::load(&project.root)?)?;
    if !config.is_script(inside) || skip.file(inside) {
        return Ok(());
    }
    let tx = rusqlite::Transaction::new_unchecked(&store.db, TransactionBehavior::Immediate)?;
    let id = store.add_project(&project)?;
    let mut touched = HashSet::new();
    match scan::script(&project, inside).and_then(|found| parse(&project.root, &found)) {
        Some(file) => drop(touched.insert(store.put(id, &file)?)),
        None => {
            if let Some(known) = store.known(id)?.get(&paths::key(inside)) {
                store.remove(known.id)?;
            }
        }
    }
    touched.extend(store.pick_originals(id)?);
    store.refresh_search(&touched)?;
    tx.commit()?;
    Ok(())
}

fn is_registry(config: &Config, inside: &str) -> Result<bool> {
    for pattern in &config.registry {
        if Glob::new(pattern).with_context(|| format!("bad registry pattern {pattern:?}"))?.compile_matcher().is_match(inside) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn read_notes(config: &Config, project: &Project, scripts: &[&str]) -> Result<Notes> {
    let mut texts = Vec::new();
    for pattern in &config.registry {
        let (folder, name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
        let matcher = Glob::new(name).with_context(|| format!("bad registry pattern {pattern:?}"))?.compile_matcher();
        let folder = Path::new(&project.root).join(folder);
        let Ok(entries) = std::fs::read_dir(&folder) else { continue }; // the project has no such registry
        let mut files: Vec<_> =
            entries.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| matcher.is_match(n))).collect();
        files.sort();
        for file in files {
            let bytes = std::fs::read(&file).with_context(|| format!("cannot read registry {}", file.display()))?;
            texts.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    Ok(registry::read(&texts, scripts, |name| config.is_script(name)))
}

fn parse_all(root: &str, files: &[&Found]) -> Vec<Parsed> {
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(files.len().max(1));
    let share = files.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let workers: Vec<_> =
            files.chunks(share).map(|part| scope.spawn(move || part.iter().filter_map(|f| parse(root, f)).collect::<Vec<_>>())).collect();
        workers.into_iter().flat_map(|w| w.join().expect("a reader thread panicked")).collect()
    })
}

/// `None` when the file disappeared between the walk and the read.
fn parse(root: &str, file: &Found) -> Option<Parsed> {
    let bytes = std::fs::read(format!("{root}/{}", file.inside)).ok()?;
    let text = decode(&bytes);
    Some(Parsed {
        inside: file.inside.clone(),
        mtime: file.mtime,
        size: file.size,
        hash: xxh3_64(&bytes) as i64,
        sketch: sketch::to_bytes(&sketch::of(&text)),
        meta: extract::extract(&paths::extension(&file.inside), &text),
    })
}

/// UTF-8, or UTF-16 with a byte order mark: PowerShell writes such files.
fn decode(bytes: &[u8]) -> String {
    let units = |read: fn([u8; 2]) -> u16| bytes[2..].as_chunks::<2>().0.iter().map(|p| read(*p)).collect::<Vec<_>>();
    match bytes {
        [0xFF, 0xFE, ..] => String::from_utf16_lossy(&units(u16::from_le_bytes)),
        [0xFE, 0xFF, ..] => String::from_utf16_lossy(&units(u16::from_be_bytes)),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Starts `jaci update` as a separate process that outlives this one and shares nothing with it.
pub fn in_background() -> Result<()> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(std::env::current_exe()?);
    command.args(["update", "--quiet"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        // A child inherits every inheritable handle. With our output pipe in its hands the caller would wait for the child.
        for name in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: both calls only take a handle number; a missing handle makes them fail harmlessly.
            unsafe { SetHandleInformation(GetStdHandle(name), HANDLE_FLAG_INHERIT, 0) };
        }
    }
    command.spawn().context("cannot start the background update")?;
    Ok(())
}

/// Notes of registries grouped for `doctor`: project name -> names that match no script.
pub fn unresolved(store: &Store) -> Result<HashMap<String, usize>> {
    let mut query = store.db.prepare("SELECT name, unresolved FROM projects WHERE unresolved <> ''")?;
    let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?.lines().count())))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
