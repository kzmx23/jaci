# Runbook

Work with an installed jaci. A new computer: [INSTALL.md](INSTALL.md).

## Every day

| You want to | Do |
|---|---|
| find a script | `jaci search "question"`, in every project - with `--all` |
| see how to run it | `jaci show <path or name>` |
| write a script that the hook has stopped | read the scripts it names; none fits - `jaci keep <number> --reason "what they cannot do"` |

The index refreshes itself. After a change of folders in `config.toml` run `jaci update`.

With the hooks a new script needs a search in the same session during the last 4 hours, key [`search_hours`](docs/admin/configuration.md#configtoml).

## Is everything in place

```
jaci doctor
pwsh -File install.ps1 -Check
```

`doctor` looks at the settings, the folders, the index and the hooks. `install.ps1 -Check` looks at the programs, the binary and the connection to Claude Code.

## Update

```
git pull
pwsh -File install.ps1 -Hooks
```

Without Claude Code leave out `-Hooks`. If the format of the index has changed, the next search builds it again; the log of stopped writes stays.

## Go back to an earlier version

```
git log --oneline
git switch --detach <commit>
pwsh -File install.ps1
```

`git switch main` and the same script bring the latest one back. An older version refuses a key of `config.toml` that it does not know (`unknown field`): remove that key.

## Save your changes

Rules and checks before a commit are in [AGENTS.md](AGENTS.md). Then:

```
git add -A
git commit
git push
```

What does not come with the repository: `config.toml`, the `.jaci.toml` files of your projects and `index.db`. Copy the first two to a new computer yourself; the index is built there. [Where they are](docs/admin/configuration.md#where-the-files-are).

## Something is wrong

| What you see | Cause and cure |
|---|---|
| `jaci stopped the write of ...: no search ... in the last 4 h` | the rule at work: run `jaci search`, then `jaci keep` or the write again |
| `jaci stopped the write of ...: a script for this job already exists` | the rule at work: read the named script |
| `jaci: write check skipped: ...` | the hook failed and let the write through; the reason follows, start with `jaci doctor` |
| `jaci: search not noticed: the event has no session_id` | the program that runs the hook does not name its session |
| the hook never stops anything | `jaci doctor` must end with `pre-write on, post-write on, post-shell on`; the script must lie in a root of `config.toml` |
| other messages and poor answers | [Troubleshooting](docs/user/troubleshooting.md) |

## Turn off or remove

- Hooks: delete the entries with `jaci.exe` from `~/.claude/settings.json`, or put back the copy `settings.json.bak-jaci-<time>`.
- Everything: `cargo uninstall jaci`, then delete `%APPDATA%\jaci`, `%LOCALAPPDATA%\jaci` and `~/.claude/commands/jaci.md`. Texts of stopped writes stay in `.jaci/drafts` of your projects.

## Start from nothing

1. Delete `index.db` ([where it is](docs/admin/configuration.md#where-the-files-are)); the log of stopped writes goes with it.
2. Run `pwsh -File install.ps1 -Hooks`: it builds the binary and the index again and keeps your `config.toml`.
