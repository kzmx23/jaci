# jaci

**Just Another Code Indexer.** Finds the script you already have before you - or your coding agent - write a new one.

Long agent sessions leave hundreds of small scripts behind. Each does its job, nobody remembers it a week later, and the same script gets written again. jaci keeps an index of them and answers a question in plain words with a few short lines. The agent reads only those lines instead of a list of every script.

```
$ jaci search "where do we load invoices"
- tools/load_invoices.py - Loads monthly invoices from the billing service and saves them as CSV files.
  run: python load_invoices.py --month 5
Details: jaci show <path>; --all searches every project
```

One binary, no server, no daemon. An answer takes about 40 ms with process start on an index of 48,000 scripts.

## Three levels

| Level | Command | What you get |
|---|---|---|
| 1 | `jaci search "question"` | up to five scripts, a line or two each |
| 2 | `jaci show <path or name>` | description, how to run it, functions, who made it and why |
| 3 | open the file | the script itself |

## Install

Needs Rust 1.91 or newer.

```
git clone https://github.com/kzmx23/jaci
cargo install --path jaci
```

Create `config.toml` in `%APPDATA%\jaci` on Windows or `~/.config/jaci` elsewhere:

```toml
# Every direct child of a root is a project.
[[roots]]
path = "C:/work/projects"

# A named root is one project. `shared` adds its scripts to the answers of every project.
[[roots]]
path = "C:/work/tools"
project = "tools"
shared = true
```

Then run `jaci update` and `jaci doctor`.

| Setting | Meaning | Default |
|---|---|---|
| `roots` | folders to index | required |
| `exclude` | extra folders to skip, by name or by path inside a project | none |
| `registry` | Markdown tables that describe scripts, paths inside a project | none |
| `extensions` | what counts as a script | py sh ps1 psm1 js mjs cjs ts bat cmd sql |
| `stale_minutes` | `search` refreshes an older index in the background | 60 |
| `drafts` | where the write hook keeps stopped texts, inside the project | .jaci/drafts |

A project may add `.jaci.toml` with its own `exclude` and with `synonyms`:

```toml
[synonyms]
"pric" = ["cost", "tariff"]   # beginning of a question word -> beginnings of words in descriptions
```

## Describe your scripts

jaci reads the module docstring or the first comment of a file. One sentence about the purpose, then the command:

```python
"""Loads monthly invoices from the billing service. Usage: python load_invoices.py --month 5"""
```

It also reads file names, function names, option names and help texts, and registry tables with the columns `file | session | task | purpose`.

## Claude Code hooks

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Write", "hooks": [{ "type": "command", "command": "C:/Users/me/.cargo/bin/jaci.exe", "args": ["hook", "pre-write"], "timeout": 5 }] }
    ],
    "PostToolUse": [
      { "matcher": "Write|Edit", "hooks": [{ "type": "command", "command": "C:/Users/me/.cargo/bin/jaci.exe", "args": ["hook", "post-write"], "async": true }] }
    ]
  }
}
```

With `args` the binary starts directly, without a shell. `async` keeps the agent from waiting for the index.

**Before a write.** If a new script repeats an existing one, the write is stopped and the agent sees up to three scripts to read. The text is not lost: it is saved as a draft. When a separate script is really needed, one command puts the draft in place and records why:

```
jaci keep 12 --reason "the old one cannot read XLSX"
```

Rewrites of existing files, new versions of a neighbour (`report_v2.py` next to `report.py`), tests, short stubs and files outside the roots pass without questions. If the check itself fails, the write goes through and you see a message.

**After a write.** The file is indexed at once, so the next question finds it.

## How the ranking works

A question word is worth its rarity times the best field it was found in: file name, beginning of the description, the rest of it, registry purpose, functions, task. The sum is multiplied by the share of question words that were found. Words are compared by their beginnings, numbers as a whole.

Questions and descriptions may be in English or Russian. A Russian question also finds scripts whose names are Russian words in Latin letters.

Copies are answered once. Nested git repositories, `node_modules`, virtual environments, build output and folders named `old` are not indexed.

## Check the quality

```
jaci bench questions.json     # [{"question": "...", "expected": ["file.py"]}]
jaci stops --sample 300       # which existing scripts would the write hook have stopped?
```

## Files

- Index: `%LOCALAPPDATA%\jaci\index.db` or `~/.local/share/jaci/index.db`. Delete it at any time; `jaci update` builds it again.
- `JACI_CONFIG_DIR` and `JACI_DATA_DIR` move the settings and the index.

Limits: scripts created by shell commands get into the index with the next refresh, not at once. Files over 1 MB are skipped.
