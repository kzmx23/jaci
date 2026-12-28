---
title: Configuration
type: reference
audience: admin
sources:
  - src/config.rs:57 # pub struct Config
  - src/config.rs:76 # pub struct Root
  - src/config.rs:87 # pub struct ProjectSettings
  - src/config.rs:12 # const NOISE
  - src/config.rs:32 # const EXTENSIONS
  - src/paths.rs:76 # pub fn config_dir
  - src/scan.rs:32 # pub fn project_of
  - src/scan.rs:98 # pub fn scripts(
status: reviewed
---

# Configuration

Two files hold the settings: `config.toml` of the user and an optional `.jaci.toml` in a project. Both are checked strictly: a misspelt key is an error, not a silent default.

## Where the files are

| What | Windows | Other systems (not checked) | Override |
|---|---|---|---|
| `config.toml` | `%APPDATA%\jaci` | `$XDG_CONFIG_HOME/jaci` or `~/.config/jaci` | `JACI_CONFIG_DIR` |
| `index.db`, `update.lock` | `%LOCALAPPDATA%\jaci` | `$XDG_DATA_HOME/jaci` or `~/.local/share/jaci` | `JACI_DATA_DIR` |
| `.jaci.toml` | root folder of a project | the same | - |
| texts of stopped writes | `.jaci/drafts` in a project | the same | key `drafts` |

The overrides name the folder itself; `jaci` is not added to them.

## config.toml

```toml
registry = ["docs/scripts.md"]
exclude = ["archive", "vendor-*"]

# Every direct child of this folder is a project.
[[roots]]
path = "C:/work/projects"

# This folder is one project, searched together with every other one.
[[roots]]
path = "C:/work/tools"
project = "tools"
shared = true
```

Keys without a section go above the first `[[roots]]`.

| Key | What it does | Default |
|---|---|---|
| `roots` | folders to index, at least one | required |
| `exclude` | more folders to skip, in every project | none |
| `registry` | [Markdown tables about scripts](../user/describe-scripts.md#keep-a-registry), paths inside a project; `*` works in the file name only | none |
| `extensions` | what counts as a script; the list replaces the default one | `py sh ps1 psm1 js mjs cjs ts bat cmd sql` |
| `stale_minutes` | `search` and the hook after a write refresh an older index in the background | 60 |
| `search_hours` | how long one search in a session opens the way for new scripts | 4 |
| `drafts` | where the hook saves the text of a stopped write, inside the project | `.jaci/drafts` |

Keys of a root:

| Key | What it does | Default |
|---|---|---|
| `path` | absolute path of the folder | required |
| `project` | the whole folder is one project with this name | every direct child is a project |
| `shared` | its scripts are added to the answers of every project; use it with `project` | `false` |

- Scripts that lie directly in a root without `project` form one more project, named after the root.
- A root may lie inside another root. Its scripts belong to the deeper one.

## .jaci.toml

```toml
exclude = ["data/raw", "copies-*"]

[synonyms]
"cost" = ["price", "tariff"]
```

| Key | What it does |
|---|---|
| `exclude` | folders to skip in this project, in addition to `config.toml` |
| `synonyms` | beginning of a question word = beginnings of words in descriptions; see [Teach it your words](../user/describe-scripts.md#teach-it-your-words) |

## What is skipped

- Folders with these names: `.git`, `node_modules`, `__pycache__`, `site-packages`, `*.dist-info`, `*venv*`, `worktrees`, `target`, `dist`, `build`, `vendor`, `.next`, `.cache`, `.tox`, `.mypy_cache`, `.pytest_cache`, `bower_components`, `old`. This list cannot be shortened.
- Folders that match `exclude`, by name (`archive`) or by path inside the project (`data/raw`).
- Folders inside a project that have their own `.git`: they are somebody else's code.
- Symbolic links.
- Empty files, files over 1,000,000 bytes, `*.d.ts` and `*.min.js`.

`.gitignore` is not used: scripts of agents often lie in ignored folders.

After a change of `roots`, `exclude`, `extensions` or `registry` run `jaci update`. Other keys act at once.
