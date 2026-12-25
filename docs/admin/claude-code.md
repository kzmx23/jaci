---
title: Claude Code: hooks and the /jaci command
type: how-to
audience: admin
sources:
  - src/hook.rs:52 # pub fn pre_write
  - src/hook.rs:80 # fn check(
  - src/hook.rs:17 # const SAME_CONTENT
  - src/hook.rs:19 # const SAME_PURPOSE
  - src/hook.rs:139 # fn is_test
  - src/hook.rs:147 # fn has_older_version
  - src/hook.rs:56 # pub fn post_write
  - src/hook.rs:68 # fn answer(
status: reviewed
---

# Claude Code: hooks and the /jaci command

With the hooks the agent cannot write a script that already exists without noticing it. With the command you search from the chat. Checked with Claude Code 2.1.358 on Windows.

## Add the hooks

Add this to `~/.claude/settings.json` and put your own path to the binary:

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

- With `args` the binary starts directly, without a shell.
- `async` keeps the agent from waiting for the index.
- If `hooks` already has these events, add the entries to their lists.

Check: `jaci doctor` ends with `pre-write on, post-write on`.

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

The hook looks at a script that is already written. A search before that is cheaper. Add a line to `CLAUDE.md`:

```markdown
Before writing a new script run `jaci search "what it should do"`; details - `jaci show <path>`.
```

## What happens before a write

The hook compares the new text with the scripts of the project and of the shared roots. It stops the write when one of them:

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

## What happens after a write

The file is read again at once, so the next question finds it. A write to a registry file refreshes the notes of its project. Scripts created by shell commands get into the index with the next refresh.

## If jaci fails

The write goes through, and you see a message such as `jaci: write check skipped: …`. The hook never blocks work because of its own error.

## Turn off

Remove the two entries from `settings.json`. The search works without them.
