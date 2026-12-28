---
title: Troubleshooting
type: how-to
audience: user
sources:
  - src/config.rs:109 # no config file
  - src/view.rs:38 # is in no project of config.toml
  - src/hook.rs:118 # the index is empty
  - src/scan.rs:13 # MAX_SIZE
  - src/update.rs:32 # try_lock
status: reviewed
---

# Troubleshooting

Start with `jaci doctor`: it checks settings, folders, the index and the hooks.

## A script is not found

| Check | What to do |
|---|---|
| `jaci show name.py` says "is not in the index" | the script is new or came past the hooks: run `jaci update` |
| still not in the index | the folder is [skipped](../admin/configuration.md#what-is-skipped), the extension is not in the list, the file is empty or larger than 1 MB, or a nested git repository holds it |
| it is in another project | `jaci search --all "…"` |
| `About` in `jaci show` is empty or vague | [describe the script](describe-scripts.md) |
| `Copies` is not empty | of equal files only one is searched, usually the one with the shortest path |

## Answers are about other people's code

Copies of repositories have good descriptions and push your scripts out. Repositories with their own `.git` are skipped, unpacked copies are not. Add their folders to `exclude` in [config.toml](../admin/configuration.md#configtoml) and run `jaci update`.

## Messages

| Message | Cause and cure |
|---|---|
| `no config file …` | create `config.toml`; the message contains an example |
| `unknown field …` | a misspelt key in `config.toml` or `.jaci.toml`: settings are checked strictly |
| `cannot read root …` | the folder of a root is gone; fix `roots` |
| `… is in no project of config.toml` | the path lies outside all roots |
| `the question has no words to search for` | only words such as "the", "of", "file", "script" were given |
| `Another update is running.` | wait for it, nothing is lost |
| `Warning: the last index update failed` | the reason is in the message; the answer comes from the old index |
| `write check skipped: …` | the hook failed and let the write through; run `jaci doctor` |
| ``the index is empty, run `jaci update` `` | the hook has nothing to compare with |

## The hook stops too much or too little

1. Run `jaci stops` in the project: it lists the pairs that the hook takes for the same work.
2. Similar descriptions of different jobs: make the first sentences different.
3. A real exception: `jaci keep <ID> --reason "…"`.

## Start again

Delete `index.db` and run `jaci update`. Only the log of stopped writes is lost with it.
