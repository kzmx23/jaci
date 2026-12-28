---
title: Getting started
type: tutorial
audience: user
sources:
  - src/main.rs:29 # enum Command
  - src/config.rs:57 # pub struct Config
  - src/view.rs:133 # pub fn refresh
status: reviewed
---

# Getting started

At the end of this page jaci answers a question about your own scripts. It shows by hand what [install.ps1](../../INSTALL.md) does for you.

## Before you start

- Windows. The code has branches for other systems, but nobody has checked them.
- Git and Rust 1.91 or newer: `cargo --version`.
- The C++ build tools, step 1 of [INSTALL.md](../../INSTALL.md).

## 1. Install

```
git clone https://github.com/kzmx23/jaci
cargo install --path jaci
jaci --version
```

The last command prints `jaci 0.1.0`. If the shell does not know `jaci`, add `%USERPROFILE%\.cargo\bin` to `PATH` and open a new terminal.

## 2. Say where your projects are

Create `%APPDATA%\jaci\config.toml`. Every direct child of a root is a project:

```toml
[[roots]]
path = "C:/work/projects"
```

Use forward slashes, or single quotes around a path with backslashes.

## 3. Build the index

```
$ jaci update
5 scripts, 5 read, 0 removed, 0.0 s
```

The first run reads every script. Later runs read only what has changed.

## 4. Ask

Go to a project folder and ask in plain words, in English or in Russian:

```
$ cd C:/work/projects/shop
$ jaci search "where do we load invoices"
- tools/load_invoices.py - Loads monthly invoices from the billing service and saves them as CSV files. Usage: python load_invoices.py --month 5
Details: jaci show <path>; --all searches every project
```

## 5. Look closer

```
$ jaci show load_invoices.py
Script: C:/work/projects/shop/tools/load_invoices.py
About: Loads monthly invoices from the billing service and saves them as CSV files. Usage: python load_invoices.py --month 5
Run: python load_invoices.py --month 5
Functions: fetch_invoices save_csv month month number, 1 to 12
Changed: 2026-12-25, 799 bytes
```

## What next

- Connect jaci to your agent, so that it looks before it writes: [Claude Code](../admin/claude-code.md).
- Answers are poor? [Describe your scripts](describe-scripts.md).
- All commands and options: [Commands](commands.md).
