---
title: Architecture
type: explanation
audience: developer
sources:
  - src/main.rs:110 # fn run(
  - src/scan.rs:72 # pub fn projects(
  - src/update.rs:75 # fn update_project
  - src/update.rs:198 # pub fn in_background
  - src/store.rs:16 # const SCHEMA
  - src/store.rs:20 # const TABLES
  - src/store.rs:262 # pub fn pick_originals
  - src/store.rs:149 # fn recreate
status: reviewed
---

# Architecture

jaci is one binary without a server. Every command opens the index, does its work and leaves. The index is a cache: everything in it except the log of stopped writes is collected from the disk again.

```mermaid
flowchart LR
    disk[Scripts on disk] --> scan
    subgraph update
        scan --> extract --> store[(index.db)]
        registry --> store
    end
    tables[Markdown registries] --> registry
    store --> search --> view[Short answer]
    write[Write of an agent] --> hook
    store --> hook --> decision[Pass or stop]
```

Which file owns what is listed in [AGENTS.md](../../AGENTS.md).

## Update

1. `scan` lists projects and walks them in parallel. A missing root is an error: silently lost scripts would look like "nothing found".
2. Files with the same time and size as in the index are not read.
3. The rest are read in parallel. `extract` takes the description, the command, names of functions and options. UTF-8 and UTF-16 with a byte order mark are understood.
4. `registry` attaches notes from Markdown tables.
5. Each project is written in one transaction. Projects that left the disk or the settings are removed at the end.

`update.lock` lets one update run at a time. The time and the last error of a full update are kept in the index; `search` shows the error.

## Freshness

| Event | What is refreshed |
|---|---|
| `search` on an empty index | everything, at once |
| `search` or a write, index older than `stale_minutes` | everything, in a separate background process |
| `Write` or `Edit` of the agent | that file |

The answer never waits for the background process. On Windows a child inherits the output pipe of its parent, and the caller would wait for the child. That is why `in_background` switches the inheritance off first.

## Index

SQLite in WAL mode, one file.

| Table | Holds |
|---|---|
| `projects` | name, root folder, names from registries that matched nothing |
| `files` | path, time, size, content hash, description, command, functions, notes, the `original` flag |
| `sketches` | content fingerprints, apart from `files` because only the hook reads them |
| `search` | FTS5 table without stored text: name, head and tail of the description, purpose, functions, task |
| `facts` | time and error of the last full update |
| `decisions` | stopped writes: time, session, path, similar scripts, draft, reason |
| `searches` | sessions and the time of their last search: a new script passes for `search_hours` after it |

**Originals.** Of files with the same content in one project one is the original: a script with a purpose from a registry, then the one with the shortest path. Only originals get into `search`, so copies do not fill the answer.

**Schema version.** `SCHEMA` is stored in `user_version`. When the numbers differ, all tables except `decisions` and `searches` are dropped, and the next search builds them again. Raise it after a change of tables or of extraction rules.

## Failure policy

- A command stops with a reason and code 2.
- A hook prints a message and lets the write through: a broken helper must not stop the work.
- An answer from an index whose last update failed starts with a warning.
