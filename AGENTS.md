# Working on jaci

- Everything is in English: code, comments, messages, documentation, commits. Cyrillic letters are allowed only in `src/lang/ru.rs`.
- Output goes into the context of an agent. Every extra line costs. A search answer stays under 1,500 characters.
- A hook never blocks work because of its own failure: it prints a `systemMessage` and exits with code 0.
- No real names, paths or data in tests and examples.

| File | Owns |
|---|---|
| `src/config.rs` | settings, what to skip, what is a script |
| `src/scan.rs` | roots, projects, walking the disk |
| `src/extract.rs` | description, usage and functions of a file |
| `src/registry.rs` | Markdown tables about scripts |
| `src/text.rs`, `src/lang/` | words, stems, languages |
| `src/sketch.rs` | content fingerprints |
| `src/store.rs` | SQLite; raise `SCHEMA` when tables or extraction rules change |
| `src/update.rs` | bringing the index in line with the disk |
| `src/search.rs` | ranking and purpose comparison |
| `src/hook.rs` | Claude Code hooks and `keep` |
| `src/view.rs` | what the commands print |
| `src/bench.rs`, `src/doctor.rs` | quality and health checks |
| `docs/` | the only place for facts about commands, settings and hooks; `README.md` links to it |
| `INSTALL.md`, `RUNBOOK.md`, `install.ps1` | a new computer; update and repair; the script that does both |
| `claude/commands/jaci.md` | source of the `/jaci` command; the copy in `~/.claude/commands` is made from it |

A change of a command, a setting, a limit or a message changes its page in `docs/` in the same commit. A change in the way to install or update changes `INSTALL.md`, `RUNBOOK.md` and `install.ps1`.

Before a commit: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. After a change in ranking or in the hook, compare `jaci bench` and `jaci stops` with the previous numbers.
