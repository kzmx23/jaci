---
title: Claude Code: hooks and the /jaci command
type: how-to
audience: admin
sources:
  - src/hook.rs:54 # pub fn pre_write
  - src/hook.rs:116 # fn check(
  - src/hook.rs:17 # const SAME_CONTENT
  - src/hook.rs:19 # const SAME_PURPOSE
  - src/hook.rs:192 # fn is_test
  - src/hook.rs:200 # fn has_older_version
  - src/hook.rs:58 # pub fn post_write
  - src/hook.rs:104 # fn answer(
status: reviewed
---

# Claude Code: hooks and the /jaci command

With the hooks the agent searches before it writes a new script and cannot repeat an existing one without noticing it. With the command you search from the chat. Checked with Claude Code 2.1.358 on Windows.

## Add the hooks

`pwsh -File install.ps1 -Hooks` in the clone adds the hooks and the command below. By hand: add this to `~/.claude/settings.json` and put your own path to the binary:

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Write", "hooks": [{ "type": "command", "command": "C:/Users/me/.cargo/bin/jaci.exe", "args": ["hook", "pre-write"], "timeout": 5 }] }
    ],
    "PostToolUse": [
      { "matcher": "Write|Edit", "hooks": [{ "type": "command", "command": "C:/Users/me/.cargo/bin/jaci.exe", "args": ["hook", "post-write"], "async": true }] },
      { "matcher": "Bash|PowerShell", "hooks": [{ "type": "command", "command": "C:/Users/me/.cargo/bin/jaci.exe", "args": ["hook", "post-shell"], "timeout": 5 }] }
    ]
  }
}
```

- With `args` the binary starts directly, without a shell.
- `async` keeps the agent from waiting for the index. Do not use it for `post-shell`: a write right after the search would not see it.
- `post-shell` tells jaci about a search in other agents that run these hooks. In Claude Code `jaci search` also marks the session itself, by `CLAUDE_CODE_SESSION_ID`, so a session that started with older settings is not stuck.
- If `hooks` already has these events, add the entries to their lists.

Check: `jaci doctor` ends with `pre-write on, post-write on, post-shell on`.

## Add the /jaci command

Copy [claude/commands/jaci.md](../../claude/commands/jaci.md) to `~/.claude/commands/`. Then in the chat:

| You type | You get |
|---|---|
| `/jaci where do we load invoices` | search in the current project |
| `/jaci all where do we load invoices` | search in every project |
| `/jaci show load_invoices.py` | details of one script |
| `/jaci doctor`, `/jaci update` | the same commands of jaci |

The agent runs jaci and lists the answers. It does not run the found scripts until you ask.

## Tell the agent to search first

The hook stops a new script without a recent search, but by then the text is already written. A search before that is cheaper. Add a line to `CLAUDE.md`:

```markdown
Before writing a new script run `jaci search "what it should do"`; details - `jaci show <path>`.
```

## What happens before a write

The hook asks two questions about a new script.

**Has the agent searched?** One `jaci search` in the session opens the way for 4 hours, in any project; the key [`search_hours`](configuration.md#configtoml) changes that. A session can live for weeks, and an old search says nothing about the next task. Without it the write stops, and `jaci keep` does not work either, even when the hook has named similar scripts:

```
jaci stopped the write of tools/draw_chart.py: no search for existing scripts in this session in the last 4 h.
Run: jaci search 'what the script does'. Then run a found script, add an option to it, or import from it. Your text is saved in .jaci/drafts/1_draw_chart.py.draft.
```

**Does a script for this job exist?** The hook compares the new text with the scripts of the project and of the shared roots. It stops the write when one of them:

- shares at least 50 % of the text, estimated by a fingerprint, or
- covers at least 85 % of the words of the new description; descriptions with fewer than 5 meaningful words are not compared.

The agent then sees up to three scripts:

```
jaci stopped the write of tools/invoices_to_excel.py: a script for this job already exists.
- tools/load_invoices.py - Loads monthly invoices from the billing service and saves them as CSV files. Usage: python load_invoices.py --month 5 [89% same purpose]
Read it, then run it, add an option to it, or import from it. Your text is saved in .jaci/drafts/1_invoices_to_excel.py.draft.
If none of them fits, put your text in place without sending it again: jaci keep 1 --reason "what the found scripts cannot do"
```

These writes pass without questions:

| Write | Why |
|---|---|
| a file that already exists | it is an edit |
| a new version of a neighbour: `load_v2.py` next to `load.py` | versions are made on purpose |
| tests: `test_*`, `*_test`, `*.test`, `*.spec`, folders `test`, `tests`, `__tests__`, `spec` | they repeat each other by nature |
| fewer than 40 words | cheaper to write than to look for |
| not a script, a skipped folder, a path outside the roots | not indexed |

A linked git worktree counts as the project of its main copy, wherever the worktree lies. Its files are checked, but not indexed.

## What happens after a write

The file is read again at once, so the next question finds it. A write to a registry file refreshes the notes of its project. Scripts created by shell commands get into the index with the next refresh.

## If jaci fails

The write goes through, and you see a message such as `jaci: write check skipped: …`. The hook never blocks work because of its own error.

## Turn off

Remove the three entries from `settings.json`. The search works without them.
