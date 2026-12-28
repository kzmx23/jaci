# jaci

**Just Another Code Indexer.** Finds the script you already have before you - or your coding agent - write a new one.

Long agent sessions leave hundreds of small scripts behind. Each does its job, nobody remembers it a week later, and the same script gets written again. jaci keeps an index of them and answers a question in plain words with a few short lines. The agent reads only those lines instead of a list of every script.

```
$ jaci search "where do we load invoices"
- tools/load_invoices.py - Loads monthly invoices from the billing service and saves them as CSV files. Usage: python load_invoices.py --month 5
Details: jaci show <path>; --all searches every project
```

One binary, no server, no daemon. An answer takes about 40 ms with process start on an index of 48,000 scripts.

| Level | Command | What you get |
|---|---|---|
| 1 | `jaci search "question"` | up to five scripts, a line or two each |
| 2 | `jaci show <path or name>` | description, how to run it, functions, who made it and why |
| 3 | open the file | the script itself |

With the hooks of Claude Code jaci also stops a new script that was not searched for or repeats an existing one, keeps the text and shows what to read instead.

## Quick start

Developed and checked on Windows. Needs PowerShell 7, Rust and the C++ build tools; [INSTALL.md](INSTALL.md) starts from a clean computer.

```
git clone https://github.com/kzmx23/jaci
cd jaci
pwsh -File install.ps1 -Projects C:\work\projects -Hooks
```

`-Projects` is the folder whose direct children are your projects. `-Hooks` connects Claude Code and is optional. Then ask the first question.

## Documentation

| Page | Read it to |
|---|---|
| [Install](INSTALL.md) | set jaci up on a new computer |
| [Runbook](RUNBOOK.md) | update, move, repair, remove |
| [Getting started](docs/user/getting-started.md) | get the first answer |
| [Commands](docs/user/commands.md) | look up a command, an option, an output line |
| [Describe scripts](docs/user/describe-scripts.md) | make scripts easy to find: first line, registry, synonyms |
| [Troubleshooting](docs/user/troubleshooting.md) | fix a poor answer or an error |
| [Configuration](docs/admin/configuration.md) | set folders, exclusions, places of files |
| [Claude Code](docs/admin/claude-code.md) | add the hooks and the `/jaci` command |
| [Architecture](docs/tech/architecture.md) | understand the index and its updates |
| [Ranking and similarity](docs/tech/ranking.md) | understand and tune answers and stops |

Rules for contributors, people and agents: [AGENTS.md](AGENTS.md).
