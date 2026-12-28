# Install jaci on a clean computer

Windows 10 or 11. The code has branches for other systems, but nobody has checked them. No account, key or password is needed: the repository is public and jaci works offline.

For an agent: "Install jaci by this file. Ask me which folder holds my projects and whether to add the hooks of Claude Code."

## 1. Programs

In a terminal:

```
winget install Git.Git
winget install Microsoft.PowerShell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

The last one is the C++ compiler and linker, several gigabytes: Rust links with them, and SQLite is built from source. Open a new terminal after that. Rust must be 1.91 or newer: `rustup update` brings an older one up to date.

## 2. Installation

```
git clone https://github.com/kzmx23/jaci
cd jaci
pwsh -File install.ps1 -Projects C:\work\projects -Hooks
```

- `-Projects` is the folder whose direct children are your projects. More folders: [config.toml](docs/admin/configuration.md#configtoml).
- `-Hooks` connects jaci to Claude Code. Leave it out if you do not use it.

The script checks the programs, builds the binary (a few minutes the first time), writes `config.toml`, builds the index and adds the hooks. You can run it again at any time: your `config.toml` stays, the hooks are not added twice, `settings.json` is copied before a change.

## 3. Check

```
pwsh -File install.ps1 -Check
```

Expected: every line starts with `ok`, the last line is `READY`. The hooks and the command `/jaci` show `off` if you did not ask for them.

Then ask a question in one of your projects:

```
jaci search "what one of your scripts does"
```

## If a step fails

| What you see | What to do |
|---|---|
| `MISSING  Rust 1.91 or newer` | install Rust or run `rustup update`, open a new terminal |
| `MISSING  C++ build tools`, or ``linker `link.exe` not found`` in the build | run the last command of step 1 |
| `NOT INSTALLED: there is no ...config.toml yet` | add `-Projects` with your folder |
| `NOT INSTALLED: the build failed` and `Access is denied` for `jaci.exe` | a session of the agent is running jaci: run the script again, or close the sessions |
| cargo cannot download crates | set `HTTPS_PROXY` to the proxy of your network |
| `The script ... requires ... PowerShell 7` | start it with `pwsh`, not with `powershell` |
| the shell does not know `jaci` | add `%USERPROFILE%\.cargo\bin` to `PATH`, open a new terminal |
| `jaci doctor` says `MISSING` for a root | fix the path in `config.toml`, run `jaci update` |

Next: [everyday work, updates and repairs](RUNBOOK.md).
