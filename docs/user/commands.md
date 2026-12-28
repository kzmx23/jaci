---
title: Commands
type: reference
audience: user
sources:
  - src/main.rs:29 # enum Command
  - src/view.rs:82 # pub fn search(
  - src/view.rs:146 # pub fn show(
  - src/view.rs:200 # pub fn update(
  - src/hook.rs:242 # pub fn keep(
  - src/bench.rs:20 # pub fn run(
  - src/bench.rs:45 # pub fn stops(
  - src/doctor.rs:8 # pub fn run(
status: reviewed
---

# Commands

| Command | What for |
|---|---|
| [`jaci search`](#jaci-search) | find a script by what it does |
| [`jaci show`](#jaci-show) | everything known about one script |
| [`jaci update`](#jaci-update) | refresh the index |
| [`jaci keep`](#jaci-keep) | write a script that the hook has stopped |
| [`jaci doctor`](#jaci-doctor) | check settings, index and hooks |
| [`jaci bench`](#jaci-bench) | measure answers to control questions |
| [`jaci stops`](#jaci-stops) | see which existing scripts the hook would have stopped |
| [`jaci hook`](#jaci-hook) | called by Claude Code, not by hand |

`jaci --help` and `jaci <command> --help` print the same options.

**Exit codes.** 0 - done; "nothing found" is also 0. 2 - an error or a wrong option; the reason is on standard error and starts with `jaci:` or `error:`.

**Current project.** The project that holds the current folder. In a folder outside all roots `search` looks in every project.

## jaci search

```
jaci search [OPTIONS] <QUESTION>...
```

| Option | Meaning | Default |
|---|---|---|
| `-a`, `--all` | look in every project | off |
| `-p`, `--project <DIR>` | look in the project that holds this folder | current folder |
| `-n`, `--limit <LIMIT>` | number of results | 5 |
| `--json` | print JSON | off |

Without `--all` the answer covers the project and the shared roots. Quotes around the question are optional, but without them the shell may change characters such as `?` and `*`.

One result is one or two lines:

```
- tools/report.py (+2 with this name) - What the script does.
  run: python report.py --week 12
```

- The path is relative to the project. For a script of another project it is absolute.
- `(+2 with this name)`: two more scripts have the same file name. The newest of the equally good ones is shown.
- The purpose is cut to 200 characters. The `run:` line appears when the command is not visible in them.

```
$ jaci search "teleport a cat"
Nothing found in shop. Use other words or --all to search every project.
```

Fields of `--json`, an array of objects:

| Field | Meaning |
|---|---|
| `path` | absolute path |
| `inside` | path inside the project |
| `project` | project name |
| `about` | description of the script; if it has none, its purpose from a registry |
| `usage` | how to run it |
| `session`, `task` | from a registry |
| `same_name` | how many more scripts have this file name |

When nothing is found, the array is empty.

## jaci show

```
jaci show <SCRIPT>
```

Accepts an absolute path, a path from the current folder, a path from an answer of `search`, or a file name. A name is looked up in the current project first, then in all of them. The newest script is shown, the others are listed as `Same name`.

```
$ jaci show compare_prices.py
Script: C:/work/projects/shop/tools/compare_prices.py
About: Compares prices of two suppliers and prints the difference per product. Usage: python compare_prices.py first.csv second.csv
Run: python compare_prices.py first.csv second.csv
Purpose: supplier comparison before a purchase
Task: choose a supplier
Session: s-104
Functions: read_prices
Changed: 2026-12-25, 524 bytes
```

`Purpose`, `Task` and `Session` come from a [registry](describe-scripts.md#keep-a-registry). `Copies` lists files of the project with the same content. Empty lines are left out.

## jaci update

```
jaci update [-q] [PATH]
```

| Argument | Meaning |
|---|---|
| `PATH` | refresh only the project that holds this path |
| `-q`, `--quiet` | print nothing |

You rarely need it: `search` refreshes an old index by itself. Run it after a change of settings, or when scripts came from outside, for example with `git pull`.

If another update is running, the command says so and leaves with code 0.

## jaci keep

```
jaci keep <ID> --reason <REASON>
```

Puts the saved text of a stopped write in place and records the reason. `ID` is the number from the message of the hook. The reason needs at least 10 characters: say what the found scripts cannot do.

```
$ jaci keep 1 --reason "the old one cannot write Excel files"
Written: C:/work/projects/shop/tools/invoices_to_excel.py
```

An existing file is never overwritten.

## jaci doctor

```
$ jaci doctor
jaci 0.1.0 C:\Users\me\.cargo\bin\jaci.exe
config: C:\Users\me\AppData\Roaming\jaci\config.toml
root: C:/work/projects ok
root: C:/work/tools ok
index: C:\Users\me\AppData\Local\jaci\index.db (0 MB), 3 projects, 6 scripts, 6 unique, 0 of them without a description
last full update: 0 min ago
stopped writes: 1, kept with a reason: 1
hooks in C:\Users\me\.claude\settings.json: pre-write on, post-write on, post-shell on
```

What to look at:

| Line | Trouble |
|---|---|
| `root: … MISSING` | the folder is gone; updates fail until you fix `config.toml` |
| `last full update: NEVER` | run `jaci update` |
| `last update FAILED: …` | the reason follows; answers may be old |
| `registry of …: N names match no script or several` | rows of a registry that jaci could not use |
| `without a description` | scripts that are found only by names of files and functions |
| `pre-write OFF`, `post-write OFF`, `post-shell OFF` | the hook is not in `~/.claude/settings.json`; other settings files are not checked |

## jaci bench

```
jaci bench [-p <DIR>] <QUESTIONS>
```

Asks control questions and counts right answers. A question is right when one of the expected file names is among the first five.

```json
[
  {"question": "where do we load invoices", "expected": ["load_invoices.py"]},
  {"question": "compare supplier prices", "expected": ["compare_prices.py"]}
]
```

```
$ jaci bench questions.json
first 2, top five 2 of 2, 0.6 ms per question
```

Every miss is printed as `MISS question -> what was found (expected …)`.

## jaci stops

```
jaci stops [-p <DIR>] [--sample <SAMPLE>]
```

Replays history: for a sample of scripts of a project it asks what the hook would have said on the day the script was written. It changes nothing. The default sample is 300 scripts, evenly spread.

```
$ jaci stops
tools/invoices_to_excel.py text 0.00 purpose 0.86
    tools/load_invoices.py
    Loads monthly invoices from the billing service and saves them as Excel files. Usage: python invoices_to_excel.py 5
    Loads monthly invoices from the billing service and saves them as CSV files. Usage: python load_invoices.py --month 5
stopped 1 of 4: same text 0, same purpose 1; 0.7 ms per script
```

## jaci hook

`jaci hook pre-write`, `jaci hook post-write` and `jaci hook post-shell` read an event of Claude Code from standard input. Setup and behaviour: [Claude Code](../admin/claude-code.md).
