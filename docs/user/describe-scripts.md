---
title: Describe scripts so that they are found
type: how-to
audience: user
sources:
  - src/extract.rs:17 # pub fn extract(
  - src/extract.rs:48 # fn leading_comment
  - src/extract.rs:93 # fn functions(
  - src/registry.rs:25 # pub fn read(
  - src/config.rs:87 # pub struct ProjectSettings
  - src/lang/en.rs:9 # USAGE_MARKERS
status: reviewed
---

# Describe scripts so that they are found

jaci finds a script by its words. No description means that only the names of the file and its functions are left. `jaci doctor` shows how many such scripts you have.

## Write the first line

Put one sentence about the purpose at the top of the file, then the command after `Usage:` or `Run:`.

```python
"""Loads monthly invoices from the billing service and saves them as CSV files. Usage: python load_invoices.py --month 5"""
```

```bash
#!/usr/bin/env bash
# Shrinks all pictures of a folder to a given width. Usage: ./resize_images.sh folder 1200
```

What is read:

| File | Source of the description |
|---|---|
| Python | the module docstring; without one, the comment at the top |
| everything else | the comment at the top of the file, up to 25 lines |

- The first 25 words weigh more than the rest. Start with the action and the object.
- A description shorter than 12 characters is ignored.
- The command ends at the first full stop followed by a space.

| Good | Poor | Why |
|---|---|---|
| Compares prices of two suppliers and prints the difference | Helper for step 3 | nobody will ask for "step 3" |
| Sends the weekly sales report to the team mailbox | Final version, fixed | says nothing about the job |

## Keep a registry

A registry is a Markdown table that says who made a script and why. It is optional.

```markdown
| File | Session | Task | Purpose |
|---|---|---|---|
| `tools/compare_prices.py` | s-104 | choose a supplier | supplier comparison before a purchase |
```

1. Name the file in `registry` of [config.toml](../admin/configuration.md#configtoml).
2. Run `jaci update`.
3. Check with `jaci show compare_prices.py`.

The first column may hold several files, `{a,b}.py`, `report_*.py` or a folder that ends with `/`. In a table with three columns the third one is the purpose. A bare file name that several scripts share is not used; `jaci doctor` counts such rows.

## Teach it your words

People say "cost", descriptions say "price". Add synonyms to `.jaci.toml` in the project folder:

```toml
[synonyms]
"cost" = ["price", "tariff"]
```

The key is the beginning of a question word, the values are the beginnings of words in descriptions. A match by synonym counts for 70 % of a direct one. The next search uses them, no update is needed.

## Check

Ask the question that you would ask in a month. If the script is not among the first five, change its first sentence. For a lasting check collect such questions in a file for [`jaci bench`](commands.md#jaci-bench).
