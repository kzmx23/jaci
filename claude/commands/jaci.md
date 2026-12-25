---
description: Find a script that already exists - jaci searches scripts by what they do
argument-hint: <question> | all <question> | show <path> | update | doctor
allowed-tools: Bash(jaci:*), PowerShell(jaci:*)
---

The user calls jaci, the index of scripts that already exist on this computer. Arguments: $ARGUMENTS

Run exactly one command in the shell, from the current folder:

| Arguments | Command |
|---|---|
| a question in plain words | `jaci search 'question'` |
| `all` or `--all`, then a question | `jaci search --all 'question'` |
| `show` and a path, a file name or the number of a result above | `jaci show 'path'` |
| `update`, `doctor` | `jaci update`, `jaci doctor` |
| any other jaci command | the same command with its options |
| nothing | `jaci --help` |

Pass the question as the user wrote it, in the same language, inside single quotes; drop single quotes from the question itself.

Then answer in the language of the user:

- After a search, list every result in the same order with its number: path, purpose, how to run it. Do not judge the results and do not open the files.
- If nothing is found in the current project, repeat the search once with `--all` and say so.
- After any other command, give its output without changes.
- Do not run, change or copy a found script until the user asks.
