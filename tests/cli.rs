//! The whole path through the binary: index, question, stopped write, kept write.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

struct World {
    dir: TempDir,
}

const LOADER: &str = r#""""Loads monthly invoices from the billing service and saves them as CSV files. Usage: python load_invoices.py --month 5"""
import argparse, csv
def load_page(client, month, page):
    return client.get("/invoices", params={"month": month, "page": page}).json()
def save_rows(path, rows):
    with open(path, "w", newline="") as target:
        writer = csv.DictWriter(target, fieldnames=["number", "client", "amount"])
        writer.writeheader()
        writer.writerows(rows)
"#;

impl World {
    fn new() -> World {
        let world = World { dir: tempfile::tempdir().unwrap() };
        world.put("work/shop/tools/load_invoices.py", LOADER);
        world.put("work/shop/tools/rotate_logs.sh", "#!/bin/bash\n# Rotates server logs and keeps the last ten archives\nset -e\n");
        world.put(
            "work/shop/docs/scripts.md",
            "| File | Session | Task | Purpose |\n|---|---|---|---|\n| `tools/rotate_logs.sh` | s7 | disk is full | Frees disk space |\n",
        );
        world.put("work/blog/publish.js", "// Publishes a draft post to the site\nlet a = 1\n");
        world.put("tools/words.py", "\"\"\"Counts words in a transcript\"\"\"\n");
        let base = world.dir.path().display();
        world.put("config/config.toml", &format!(
            "registry = ['docs/scripts.md']\n[[roots]]\npath = '{base}/work'\n[[roots]]\npath = '{base}/tools'\nproject = 'tools'\nshared = true\n"
        ));
        let out = world.jaci("work/shop", &["update"]);
        assert!(text(&out).starts_with("4 scripts, 4 read"), "{}", text(&out));
        world
    }

    fn path(&self, inside: &str) -> PathBuf {
        self.dir.path().join(inside)
    }

    fn put(&self, inside: &str, content: &str) {
        let path = self.path(inside);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn command(&self, folder: &str, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_jaci"));
        command.args(args).current_dir(self.path(folder));
        command.env("JACI_CONFIG_DIR", self.path("config")).env("JACI_DATA_DIR", self.path("data"));
        command.env_remove("CLAUDE_CODE_SESSION_ID");
        command
    }

    fn jaci(&self, folder: &str, args: &[&str]) -> Output {
        self.command(folder, args).output().unwrap()
    }

    /// Runs a hook the way Claude Code does.
    fn hook(&self, event: &str, file: &str, content: &str) -> Value {
        self.event(event, "s1", json!({ "file_path": file, "content": content }))
    }

    /// Tells jaci that the agent ran a shell command.
    fn shell(&self, session: &str, command: &str) {
        assert_eq!(self.event("post-shell", session, json!({ "command": command })), Value::Null);
    }

    /// Moves every remembered search into the past.
    fn age_searches(&self, hours: i64) {
        let db = rusqlite::Connection::open(self.path("data/index.db")).unwrap();
        assert!(db.execute("UPDATE searches SET at = at - ?1", [hours * 3600]).unwrap() > 0);
    }

    fn event(&self, event: &str, session: &str, input: Value) -> Value {
        let input = json!({ "session_id": session, "cwd": self.path("work/shop"), "tool_input": input });
        let mut child = self.command("work/shop", &["hook", event]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "a hook must never fail");
        if out.stdout.is_empty() { Value::Null } else { serde_json::from_slice(&out.stdout).unwrap() }
    }

    fn denial(&self, file: &str, content: &str) -> Option<String> {
        let answer = self.hook("pre-write", file, content);
        let output = &answer["hookSpecificOutput"];
        (output["permissionDecision"] == "deny").then(|| output["permissionDecisionReason"].as_str().unwrap().to_string())
    }
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn copy_of_loader() -> String {
    LOADER.replace("load_invoices.py", "get_bills.py").replace("page", "sheet")
}

#[test]
fn search_answers_from_descriptions_names_and_the_registry() {
    let world = World::new();
    let answer = text(&world.jaci("work/shop/tools", &["search", "where", "do", "we", "load", "invoices"]));
    assert!(answer.starts_with("- tools/load_invoices.py - Loads monthly invoices"), "{answer}");
    assert!(answer.len() < 1500);
    assert!(text(&world.jaci("work/shop", &["search", "free disk space"])).starts_with("- tools/rotate_logs.sh"));
    assert!(
        text(&world.jaci("work/shop", &["search", "count words in a transcript"])).contains("tools/words.py"),
        "shared tools belong to every project"
    );
    assert!(text(&world.jaci("work/shop", &["search", "publish a post"])).starts_with("Nothing found in shop"));
    assert!(text(&world.jaci("work/shop", &["search", "--all", "publish a post"])).contains("work/blog/publish.js"));
}

#[test]
fn json_answer_is_machine_readable() {
    let world = World::new();
    let rows: Value = serde_json::from_slice(&world.jaci("work/shop", &["search", "--json", "rotate logs"]).stdout).unwrap();
    assert_eq!(rows[0]["inside"], "tools/rotate_logs.sh");
    assert_eq!(rows[0]["session"], "s7");
}

#[test]
fn show_finds_a_script_by_any_spelling() {
    let world = World::new();
    for (folder, script) in [
        ("work/shop", "tools/load_invoices.py"),
        ("work/shop/docs", "tools/load_invoices.py"),
        ("work/shop/tools", "load_invoices.py"),
        ("work/blog", "load_invoices.py"),
    ] {
        let card = text(&world.jaci(folder, &["show", script]));
        assert!(
            card.contains("Run: python load_invoices.py --month 5") && card.contains("Functions: load_page save_rows"),
            "{folder}: {card}"
        );
    }
    assert_eq!(world.jaci("work/shop", &["show", "no_such.py"]).status.code(), Some(2));
}

#[test]
fn a_second_script_for_the_same_job_is_stopped_and_can_be_kept() {
    let world = World::new();
    let reason = world.denial("jobs/get_bills.py", &copy_of_loader()).expect("the write must be stopped");
    assert!(reason.contains("tools/load_invoices.py") && reason.contains("jaci keep 1 --reason"), "{reason}");
    assert!(!world.path("work/shop/jobs/get_bills.py").exists());

    assert_eq!(world.jaci("work/shop", &["keep", "1", "--reason", "no"]).status.code(), Some(2), "a reason is required");
    assert_eq!(
        world.jaci("work/blog", &["keep", "1", "--reason", "the old one cannot read sheets"]).status.code(),
        Some(2),
        "search first"
    );
    world.shell("s1", "jaci search 'load invoices'");
    let kept = world.jaci("work/blog", &["keep", "1", "--reason", "the old one cannot read sheets"]);
    assert!(kept.status.success(), "{}", text(&kept));
    assert_eq!(std::fs::read_to_string(world.path("work/shop/jobs/get_bills.py")).unwrap(), copy_of_loader());
    assert!(text(&world.jaci("work/shop", &["show", "jobs/get_bills.py"])).contains("Loads monthly invoices"), "a kept script is indexed");
    let again = world.jaci("work/shop", &["keep", "1", "--reason", "the old one cannot read sheets"]);
    let message = String::from_utf8_lossy(&again.stderr);
    assert_eq!(again.status.code(), Some(2), "never overwrites");
    assert!(message.contains("already exists") && !message.contains("draft"), "the draft is gone: {message}");
}

#[test]
fn a_new_script_waits_for_a_search_in_the_same_session() {
    let world = World::new();
    let chart = "\"\"\"Draws a chart of server load by hour for the weekly report\"\"\"\n".to_string()
        + &"value = measure(hour) + offset * scale\n".repeat(20);
    let reason = world.denial("tools/draw_chart.py", &chart).expect("no search yet");
    assert!(reason.contains("jaci search") && reason.contains("jaci keep 1 --reason"), "{reason}");
    let early = world.jaci("work/shop", &["keep", "1", "--reason", "nothing draws charts here"]);
    assert_eq!(early.status.code(), Some(2), "keep is not a way around the search");
    assert!(text(&early).contains("jaci search"), "{}", text(&early));

    world.shell("s2", "jaci search 'draw a chart'");
    world.shell("s1", "echo jaci is a search tool; jaci show x.py");
    assert!(world.denial("tools/draw_chart.py", &chart).is_some(), "another session or another command does not count");

    world.shell("s1", "cd tools && \"C:/Users/me/.cargo/bin/jaci.exe\" search --all 'draw a chart'");
    assert_eq!(world.denial("tools/draw_chart.py", &chart), None);
    assert!(world.denial("jobs/get_bills.py", &copy_of_loader()).is_some(), "a similar script is stopped after a search too");
    let kept = world.jaci("work/shop", &["keep", "1", "--reason", "nothing draws charts here"]);
    assert!(kept.status.success(), "{}", text(&kept));
    assert_eq!(std::fs::read_to_string(world.path("work/shop/tools/draw_chart.py")).unwrap(), chart);
}

#[test]
fn an_old_search_does_not_open_the_way_in_a_long_session() {
    let world = World::new();
    let chart = "\"\"\"Draws a chart of server load by hour for the weekly report\"\"\"\n".to_string()
        + &"value = measure(hour) + offset * scale\n".repeat(20);
    world.shell("s1", "jaci search 'draw a chart'");
    world.age_searches(3);
    assert_eq!(world.denial("tools/draw_chart.py", &chart), None, "the search is recent");
    world.age_searches(2);
    let reason = world.denial("tools/draw_chart.py", &chart).expect("the search is five hours old");
    assert!(reason.contains("in the last 4 h"), "{reason}");
    let early = world.jaci("work/shop", &["keep", "1", "--reason", "nothing draws charts here"]);
    assert_eq!(early.status.code(), Some(2), "keep needs a recent search too");
    world.shell("s1", "jaci search 'draw a chart'");
    assert_eq!(world.denial("tools/draw_chart.py", &chart), None);
}

#[test]
fn a_search_names_the_session_of_claude_code_without_a_hook() {
    let world = World::new();
    let chart = "\"\"\"Draws a chart of server load by hour for the weekly report\"\"\"\n".to_string()
        + &"value = measure(hour) + offset * scale\n".repeat(20);
    assert!(world.denial("tools/draw_chart.py", &chart).is_some());
    let mut search = world.command("work/shop", &["search", "draw a chart"]);
    assert!(search.env("CLAUDE_CODE_SESSION_ID", "s1").output().unwrap().status.success());
    assert_eq!(world.denial("tools/draw_chart.py", &chart), None);
}

#[test]
fn an_event_without_a_session_is_reported_and_does_not_block() {
    let world = World::new();
    let chart = "\"\"\"Draws a chart of server load by hour for the weekly report\"\"\"\n".to_string()
        + &"value = measure(hour) + offset * scale\n".repeat(20);
    let answer = world.event("pre-write", "", json!({ "file_path": "tools/draw_chart.py", "content": chart }));
    assert!(answer["systemMessage"].as_str().unwrap().contains("session_id"), "{answer}");
    let answer = world.event("post-shell", "", json!({ "command": "jaci search x" }));
    assert!(answer["systemMessage"].as_str().unwrap().contains("session_id"), "{answer}");
}

#[test]
fn a_git_worktree_belongs_to_the_project_of_the_main_copy() {
    let world = World::new();
    let main = world.path("work/shop").display().to_string().replace('\\', "/");
    world.put("copies/one/shop/.git", &format!("gitdir: {main}/.git/worktrees/one\n"));
    let script = world.path("copies/one/shop/jobs/get_bills.py");
    let reason = world.denial(script.to_str().unwrap(), &copy_of_loader()).expect("the worktree is checked like the project");
    assert!(reason.contains("tools/load_invoices.py"), "{reason}");
    assert!(reason.contains(&format!("{main}/.jaci/drafts/1_get_bills.py.draft")), "the draft is named by its full path: {reason}");
    assert!(text(&world.jaci("copies/one/shop", &["show", "tools/load_invoices.py"])).contains("Loads monthly invoices"));
    let answer = text(&world.jaci("copies/one/shop", &["search", "load invoices"]));
    assert!(answer.starts_with("- tools/load_invoices.py"), "a search inside the worktree looks in the project: {answer}");
    world.shell("s1", "jaci search 'load invoices'");
    let kept = world.jaci("work/shop", &["keep", "1", "--reason", "the old one cannot read sheets"]);
    assert!(kept.status.success(), "{}", text(&kept));
    assert!(script.exists() && !world.path("work/shop/jobs/get_bills.py").exists(), "the text goes where the agent wanted it");

    world.put("copies/sub/.git", "gitdir: ../.git/modules/sub\n");
    let foreign = world.path("copies/sub/get_bills.py");
    assert_eq!(world.denial(foreign.to_str().unwrap(), &copy_of_loader()), None, "a submodule is not a worktree");
}

#[test]
fn other_writes_pass_silently() {
    let world = World::new();
    world.shell("s1", "jaci search 'chart of server load'");
    let other = "\"\"\"Draws a chart of server load by hour for the weekly report\"\"\"\n".to_string()
        + &"value = measure(hour) + offset * scale\n".repeat(20);
    for (file, content) in [
        ("tools/draw_chart.py", other.as_str()),
        ("tools/load_invoices.py", &copy_of_loader()),    // an existing file is being rewritten
        ("tools/v2_load_invoices.py", &copy_of_loader()), // the next version of a neighbour
        ("tests/test_load.py", &copy_of_loader()),
        ("node_modules/x/load.py", &copy_of_loader()),
        ("notes/load.md", &copy_of_loader()),
        ("tools/stub.py", "print(1)\n"),
    ] {
        assert_eq!(world.hook("pre-write", file, content), Value::Null, "{file}");
    }
    let outside = world.path("elsewhere/load.py");
    assert_eq!(world.hook("pre-write", outside.to_str().unwrap(), &copy_of_loader()), Value::Null);
}

#[test]
fn a_new_file_is_found_right_after_the_write() {
    let world = World::new();
    world.put("work/shop/tools/new_report.py", "\"\"\"Builds the quarterly tax report\"\"\"\n");
    assert_eq!(world.hook("post-write", "tools/new_report.py", ""), Value::Null);
    assert!(text(&world.jaci("work/shop", &["search", "quarterly tax report"])).starts_with("- tools/new_report.py"));
    world.put("work/shop/docs/scripts.md", "| `tools/new_report.py` | s9 | audit | Data for the auditor |\n");
    world.hook("post-write", "docs/scripts.md", "");
    assert!(text(&world.jaci("work/shop", &["search", "auditor"])).starts_with("- tools/new_report.py"), "registry edits are indexed");
    std::fs::remove_file(world.path("work/shop/tools/new_report.py")).unwrap();
    world.jaci("work/shop", &["update"]);
    assert!(text(&world.jaci("work/shop", &["search", "quarterly tax report"])).starts_with("Nothing found"));
}

#[test]
fn a_broken_check_is_visible_and_does_not_block() {
    let world = World::new();
    world.put("config/config.toml", "roots = 5");
    let answer = world.hook("pre-write", "jobs/get_bills.py", &copy_of_loader());
    assert!(answer["systemMessage"].as_str().unwrap().contains("write check skipped"), "{answer}");
    assert_eq!(world.jaci("work/shop", &["search", "invoices"]).status.code(), Some(2));
}

#[test]
fn an_old_index_answers_at_once_and_refreshes_in_the_background() {
    let world = World::new();
    let config = std::fs::read_to_string(world.path("config/config.toml")).unwrap();
    world.put("config/config.toml", &format!("stale_minutes = 0\n{config}"));
    for n in 0..400 {
        world.put(&format!("work/shop/many/part_{n}.py"), &format!("\"\"\"Part number {n} of the nightly import\"\"\"\n"));
    }
    std::thread::sleep(Duration::from_millis(1100));
    assert!(text(&world.jaci("work/shop", &["search", "invoices"])).starts_with("- tools/load_invoices.py"));
    let started = Instant::now();
    while !text(&world.jaci("work/shop", &["search", "nightly import"])).starts_with("- many/") {
        assert!(started.elapsed() < Duration::from_secs(20), "the background update did not finish");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn doctor_reports_every_part() {
    let world = World::new();
    let report = text(&world.jaci("work/shop", &["doctor"]));
    for part in ["config:", "root:", "3 projects, 4 scripts", "last full update: 0 min ago", "pre-write"] {
        assert!(report.contains(part), "{part} is missing in\n{report}");
    }
    assert!(Path::new(env!("CARGO_BIN_EXE_jaci")).exists());
}
