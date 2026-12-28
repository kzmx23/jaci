//! The index: one SQLite file with script facts and a full-text table.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::extract::Meta;
use crate::paths;
use crate::registry::Note;
use crate::scan::Project;
use crate::text::{first_words, index_text};

/// Raise when the tables or the extraction rules change: the index is rebuilt.
const SCHEMA: i64 = 4;
/// The first words of a description say what the script is for; the rest is detail.
pub const HEAD_WORDS: usize = 25;

const TABLES: &str = "
CREATE TABLE projects(id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, name TEXT NOT NULL, root TEXT NOT NULL, unresolved TEXT NOT NULL DEFAULT '');
CREATE TABLE files(
    id INTEGER PRIMARY KEY, project INTEGER NOT NULL REFERENCES projects(id), key TEXT NOT NULL, inside TEXT NOT NULL, name TEXT NOT NULL,
    mtime INTEGER NOT NULL, size INTEGER NOT NULL, hash INTEGER NOT NULL,
    description TEXT NOT NULL, usage TEXT NOT NULL, functions TEXT NOT NULL,
    session TEXT NOT NULL DEFAULT '', task TEXT NOT NULL DEFAULT '', purpose TEXT NOT NULL DEFAULT '',
    original INTEGER NOT NULL DEFAULT 0, UNIQUE(project, key));
CREATE TABLE sketches(id INTEGER PRIMARY KEY, sketch BLOB NOT NULL);
CREATE INDEX files_original ON files(original, project);
CREATE INDEX files_name ON files(name COLLATE NOCASE, project);
CREATE INDEX files_hash ON files(project, hash);
CREATE VIRTUAL TABLE search USING fts5(name, head, tail, purpose, functions, task,
    content='', contentless_delete=1, detail=column, tokenize=\"unicode61 remove_diacritics 0\", prefix='3 4 5');
CREATE TABLE facts(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE decisions(id INTEGER PRIMARY KEY, at INTEGER NOT NULL, session TEXT NOT NULL, path TEXT NOT NULL, similar TEXT NOT NULL,
    draft TEXT NOT NULL, reason TEXT NOT NULL DEFAULT '');
CREATE TABLE searches(session TEXT PRIMARY KEY, at INTEGER NOT NULL);
";

pub struct Store {
    pub db: Connection,
}

/// A script as the index knows it.
#[derive(Debug, Clone)]
pub struct Script {
    pub id: i64,
    pub project_id: i64,
    pub project: String,
    pub root: String,
    pub inside: String,
    pub name: String,
    pub mtime: i64,
    pub size: i64,
    pub hash: i64,
    pub description: String,
    pub usage: String,
    pub functions: String,
    pub note: Note,
}

impl Script {
    pub fn path(&self) -> String {
        format!("{}/{}", self.root, self.inside)
    }

    /// What the script is for: its own words first, the registry second.
    pub fn about(&self) -> &str {
        if self.description.is_empty() { &self.note.purpose } else { &self.description }
    }

    fn from_row(row: &Row) -> rusqlite::Result<Script> {
        Ok(Script {
            id: row.get(0)?,
            project: row.get(1)?,
            root: row.get(2)?,
            inside: row.get(3)?,
            name: row.get(4)?,
            mtime: row.get(5)?,
            size: row.get(6)?,
            hash: row.get(7)?,
            description: row.get(8)?,
            usage: row.get(9)?,
            functions: row.get(10)?,
            note: Note { session: row.get(11)?, task: row.get(12)?, purpose: row.get(13)? },
            project_id: row.get(14)?,
        })
    }
}

const SCRIPT: &str = "SELECT f.id, p.name, p.root, f.inside, f.name, f.mtime, f.size, f.hash, f.description, f.usage, f.functions,
    f.session, f.task, f.purpose, f.project FROM files f JOIN projects p ON p.id = f.project";

/// What was read from a file on disk.
pub struct Parsed {
    pub inside: String,
    pub mtime: i64,
    pub size: i64,
    pub hash: i64,
    pub sketch: Vec<u8>,
    pub meta: Meta,
}

/// A write stopped by the hook.
#[derive(Debug, Clone)]
pub struct Decision {
    pub at: i64,
    pub session: String,
    pub path: String,
    pub similar: String,
    pub draft: String,
}

pub struct Known {
    pub id: i64,
    pub mtime: i64,
    pub size: i64,
}

impl Store {
    pub fn file() -> Result<PathBuf> {
        Ok(paths::data_dir()?.join("index.db"))
    }

    pub fn open() -> Result<Store> {
        Store::open_at(&Store::file()?)
    }

    pub fn open_at(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        let db = Connection::open(path).with_context(|| format!("cannot open the index {}", path.display()))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        let mut store = Store { db };
        if store.schema()? != SCHEMA {
            store.recreate()?;
        }
        Ok(store)
    }

    fn schema(&self) -> Result<i64> {
        Ok(self.db.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    /// Drops everything except the logs of decisions and searches, which cannot be collected again.
    fn recreate(&mut self) -> Result<()> {
        let tx = self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let current: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if current != SCHEMA {
            tx.execute_batch("DROP TABLE IF EXISTS search; DROP TABLE IF EXISTS sketches; DROP TABLE IF EXISTS files; DROP TABLE IF EXISTS projects; DROP TABLE IF EXISTS facts;")?;
            let kept =
                |sql: String, table: &str| sql.replace(&format!("CREATE TABLE {table}"), &format!("CREATE TABLE IF NOT EXISTS {table}"));
            tx.execute_batch(&["decisions", "searches"].into_iter().fold(TABLES.to_string(), kept))?;
            tx.pragma_update(None, "user_version", SCHEMA)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn fact(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM facts WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_fact(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute("INSERT INTO facts VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2", [key, value])?;
        Ok(())
    }

    pub fn project_id(&self, project: &Project) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT id FROM projects WHERE key = ?1", [paths::key(&project.root)], |r| r.get(0)).optional()?)
    }

    pub fn add_project(&self, project: &Project) -> Result<i64> {
        self.db.execute(
            "INSERT INTO projects(key, name, root) VALUES(?1, ?2, ?3) ON CONFLICT(key) DO UPDATE SET name = ?2, root = ?3",
            params![paths::key(&project.root), project.name, project.root],
        )?;
        self.project_id(project)?.context("the project was not stored")
    }

    /// Forgets projects that are no longer on disk or in the settings.
    pub fn keep_projects(&self, ids: &HashSet<i64>) -> Result<()> {
        let mut query = self.db.prepare("SELECT id FROM projects")?;
        let all: Vec<i64> = query.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for id in all.into_iter().filter(|id| !ids.contains(id)) {
            self.db.execute("DELETE FROM search WHERE rowid IN (SELECT id FROM files WHERE project = ?1)", [id])?;
            self.db.execute("DELETE FROM sketches WHERE id IN (SELECT id FROM files WHERE project = ?1)", [id])?;
            self.db.execute("DELETE FROM files WHERE project = ?1", [id])?;
            self.db.execute("DELETE FROM projects WHERE id = ?1", [id])?;
        }
        Ok(())
    }

    /// Scripts of a project by path key.
    pub fn known(&self, project: i64) -> Result<HashMap<String, Known>> {
        let mut query = self.db.prepare_cached("SELECT key, id, mtime, size FROM files WHERE project = ?1")?;
        let rows = query.query_map([project], |r| Ok((r.get(0)?, Known { id: r.get(1)?, mtime: r.get(2)?, size: r.get(3)? })))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remove(&self, id: i64) -> Result<()> {
        self.db.prepare_cached("DELETE FROM search WHERE rowid = ?1")?.execute([id])?;
        self.db.prepare_cached("DELETE FROM sketches WHERE id = ?1")?.execute([id])?;
        self.db.prepare_cached("DELETE FROM files WHERE id = ?1")?.execute([id])?;
        Ok(())
    }

    pub fn put(&self, project: i64, file: &Parsed) -> Result<i64> {
        let sql = "INSERT INTO files(project, key, inside, name, mtime, size, hash, description, usage, functions)
            VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(project, key) DO UPDATE SET inside = ?3, name = ?4, mtime = ?5, size = ?6, hash = ?7,
            description = ?8, usage = ?9, functions = ?10 RETURNING id";
        let name = paths::file_name(&file.inside);
        let meta = &file.meta;
        let id = self.db.prepare_cached(sql)?.query_row(
            params![
                project,
                paths::key(&file.inside),
                file.inside,
                name,
                file.mtime,
                file.size,
                file.hash,
                meta.description,
                meta.usage,
                meta.functions
            ],
            |r| r.get(0),
        )?;
        self.db.prepare_cached("INSERT OR REPLACE INTO sketches VALUES(?1, ?2)")?.execute(params![id, file.sketch])?;
        Ok(id)
    }

    /// Stores registry notes; returns scripts whose note changed.
    pub fn set_notes(&self, project: i64, notes: &HashMap<String, Note>, unresolved: &[String]) -> Result<Vec<i64>> {
        self.db.execute("UPDATE projects SET unresolved = ?2 WHERE id = ?1", params![project, unresolved.join("\n")])?;
        let mut query = self.db.prepare_cached("SELECT id, inside, session, task, purpose FROM files WHERE project = ?1")?;
        let rows: Vec<(i64, String, Note)> = query
            .query_map([project], |r| Ok((r.get(0)?, r.get(1)?, Note { session: r.get(2)?, task: r.get(3)?, purpose: r.get(4)? })))?
            .collect::<rusqlite::Result<_>>()?;
        let mut changed = Vec::new();
        for (id, inside, old) in rows {
            let new = notes.get(&inside).cloned().unwrap_or_default();
            if new != old {
                self.db.prepare_cached("UPDATE files SET session = ?2, task = ?3, purpose = ?4 WHERE id = ?1")?.execute(params![
                    id,
                    new.session,
                    new.task,
                    new.purpose
                ])?;
                changed.push(id);
            }
        }
        Ok(changed)
    }

    /// Of equal files one is the original: described in the registry, then with the shortest path. Only originals are searched.
    /// Returns scripts whose role changed.
    pub fn pick_originals(&self, project: i64) -> Result<Vec<i64>> {
        let sql = "SELECT id FROM (SELECT id, original, row_number() OVER
            (PARTITION BY hash ORDER BY purpose = '', length(inside), inside) = 1 AS best FROM files WHERE project = ?1) WHERE original <> best";
        let changed: Vec<i64> = self.db.prepare_cached(sql)?.query_map([project], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for id in &changed {
            self.db.prepare_cached("UPDATE files SET original = 1 - original WHERE id = ?1")?.execute([id])?;
        }
        Ok(changed)
    }

    /// Rewrites the search rows of the given scripts.
    pub fn refresh_search(&self, ids: &HashSet<i64>) -> Result<()> {
        for id in ids {
            self.db.prepare_cached("DELETE FROM search WHERE rowid = ?1")?.execute([id])?;
            let sql = "SELECT name, description, purpose, functions, task FROM files WHERE id = ?1 AND original = 1";
            let row: Option<[String; 5]> =
                self.db.prepare_cached(sql)?.query_row([id], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])).optional()?;
            let Some([name, description, purpose, functions, task]) = row else { continue };
            let head = first_words(&description, HEAD_WORDS);
            let tail = &description[head.len()..];
            self.db
                .prepare_cached("INSERT INTO search(rowid, name, head, tail, purpose, functions, task) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
                .execute(params![
                    id,
                    index_text(&name),
                    index_text(head),
                    index_text(tail),
                    index_text(&purpose),
                    index_text(&functions),
                    index_text(&task)
                ])?;
        }
        Ok(())
    }

    /// Ids of searchable scripts of the given projects; `None` means every project.
    pub fn originals(&self, projects: Option<&[i64]>) -> Result<HashSet<i64>> {
        let Some(projects) = projects else {
            let mut query = self.db.prepare_cached("SELECT id FROM files WHERE original = 1")?;
            return Ok(query.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?);
        };
        let mut out = HashSet::new();
        let mut query = self.db.prepare_cached("SELECT id FROM files WHERE original = 1 AND project = ?1")?;
        for project in projects {
            for id in query.query_map([project], |r| r.get(0))? {
                out.insert(id?);
            }
        }
        Ok(out)
    }

    /// Fingerprints of the searchable scripts of the given projects.
    pub fn each_sketch(&self, projects: &[i64], mut visit: impl FnMut(i64, &[u8])) -> Result<()> {
        let sql = "SELECT s.id, s.sketch FROM files f JOIN sketches s ON s.id = f.id WHERE f.original = 1 AND f.project = ?1";
        let mut query = self.db.prepare_cached(sql)?;
        for project in projects {
            let mut rows = query.query([project])?;
            while let Some(row) = rows.next()? {
                visit(row.get(0)?, row.get_ref(1)?.as_blob()?);
            }
        }
        Ok(())
    }

    /// Logs a stopped write; returns its number for `jaci keep`.
    pub fn add_decision(&self, decision: &Decision) -> Result<i64> {
        self.db.execute(
            "INSERT INTO decisions(at, session, path, similar, draft) VALUES(?1, ?2, ?3, ?4, ?5)",
            params![decision.at, decision.session, decision.path, decision.similar, decision.draft],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn add_search(&self, session: &str, at: i64) -> Result<()> {
        self.db.execute("INSERT INTO searches VALUES(?1, ?2) ON CONFLICT(session) DO UPDATE SET at = ?2", params![session, at])?;
        Ok(())
    }

    pub fn has_searched(&self, session: &str, since: i64) -> Result<bool> {
        let found = "SELECT EXISTS(SELECT 1 FROM searches WHERE session = ?1 AND at >= ?2)";
        Ok(self.db.query_row(found, params![session, since], |r| r.get(0))?)
    }

    pub fn set_draft(&self, id: i64, draft: &str) -> Result<()> {
        self.db.execute("UPDATE decisions SET draft = ?2 WHERE id = ?1", params![id, draft])?;
        Ok(())
    }

    pub fn set_reason(&self, id: i64, reason: &str) -> Result<()> {
        self.db.execute("UPDATE decisions SET reason = ?2 WHERE id = ?1", params![id, reason])?;
        Ok(())
    }

    pub fn decision(&self, id: i64) -> Result<Option<Decision>> {
        let sql = "SELECT at, session, path, similar, draft FROM decisions WHERE id = ?1";
        let read = |r: &Row| Ok(Decision { at: r.get(0)?, session: r.get(1)?, path: r.get(2)?, similar: r.get(3)?, draft: r.get(4)? });
        Ok(self.db.query_row(sql, [id], read).optional()?)
    }

    pub fn name(&self, id: i64) -> Result<String> {
        Ok(self.db.prepare_cached("SELECT name FROM files WHERE id = ?1")?.query_row([id], |r| r.get(0))?)
    }

    pub fn script(&self, id: i64) -> Result<Script> {
        Ok(self.db.prepare_cached(&format!("{SCRIPT} WHERE f.id = ?1"))?.query_row([id], Script::from_row)?)
    }

    pub fn script_at(&self, project: i64, inside: &str) -> Result<Option<Script>> {
        let sql = format!("{SCRIPT} WHERE f.project = ?1 AND f.key = ?2");
        Ok(self.db.prepare_cached(&sql)?.query_row(params![project, paths::key(inside)], Script::from_row).optional()?)
    }

    pub fn scripts_named(&self, project: Option<i64>, name: &str) -> Result<Vec<Script>> {
        let scope = if project.is_some() { "f.project = ?1" } else { "?1 IS NULL" };
        let sql = format!("{SCRIPT} WHERE f.name = ?2 COLLATE NOCASE AND {scope} ORDER BY f.mtime DESC");
        Ok(self.db.prepare_cached(&sql)?.query_map(params![project, name], Script::from_row)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Other files of the same project with the same content.
    pub fn copies(&self, script: &Script) -> Result<Vec<String>> {
        let sql =
            "SELECT inside FROM files WHERE hash = ?1 AND id <> ?2 AND project = (SELECT project FROM files WHERE id = ?2) ORDER BY inside";
        Ok(self.db.prepare_cached(sql)?.query_map(params![script.hash, script.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
}
