//! Just Another Code Indexer: find the script you already have before writing a new one.
mod bench;
mod config;
mod doctor;
mod extract;
mod hook;
mod lang;
mod paths;
mod registry;
mod scan;
mod search;
mod sketch;
mod store;
mod text;
mod update;
mod view;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about, max_term_width = 100)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Find scripts by what they do; the question may be in English or Russian
    Search {
        /// Question in plain words
        #[arg(required = true)]
        question: Vec<String>,
        /// Look in every project, not only in the current one
        #[arg(short, long)]
        all: bool,
        /// Look in the project that holds this folder
        #[arg(short, long, value_name = "DIR")]
        project: Option<String>,
        /// Number of results
        #[arg(short = 'n', long, default_value_t = 5)]
        limit: usize,
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Show what is known about one script: purpose, how to run it, functions, origin
    Show {
        /// Path or file name
        script: String,
    },
    /// Refresh the index
    Update {
        /// Only the project that holds this path
        path: Option<String>,
        /// Print nothing
        #[arg(short, long)]
        quiet: bool,
    },
    /// Claude Code hooks: read the event from standard input
    Hook {
        #[command(subcommand)]
        event: HookEvent,
    },
    /// Write a script that the hook has stopped
    Keep {
        /// Number from the hook message
        id: i64,
        /// What the found scripts cannot do
        #[arg(long)]
        reason: String,
    },
    /// Check settings, index and hooks
    Doctor,
    /// Replay the history of a project: which scripts would the hook have stopped?
    Stops {
        #[arg(short, long, value_name = "DIR")]
        project: Option<String>,
        /// How many scripts to check
        #[arg(long, default_value_t = 300)]
        sample: usize,
    },
    /// Check answers to control questions: [{"question": "...", "expected": ["file.py"]}]
    Bench {
        questions: std::path::PathBuf,
        /// Project to search in; the current one by default
        #[arg(short, long, value_name = "DIR")]
        project: Option<String>,
    },
}

#[derive(Subcommand)]
enum HookEvent {
    /// PreToolUse of Write: stop a script that already exists or was not searched for
    PreWrite,
    /// PostToolUse of Write and Edit: index the file
    PostWrite,
    /// PostToolUse of shell tools: remember that the agent has searched
    PostShell,
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!("jaci: {error:#}");
        std::process::exit(2);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Search { question, all, project, limit, json } => {
            view::search(&question.join(" "), &view::Scope { all, project }, limit, json)?;
            hook::remember_search()
        }
        Command::Show { script } => view::show(&script),
        Command::Update { path, quiet } => view::update(path.as_deref(), quiet),
        Command::Hook { event: HookEvent::PreWrite } => hook::pre_write(),
        Command::Hook { event: HookEvent::PostWrite } => hook::post_write(),
        Command::Hook { event: HookEvent::PostShell } => hook::post_shell(),
        Command::Keep { id, reason } => hook::keep(id, &reason),
        Command::Doctor => doctor::run(),
        Command::Stops { project, sample } => bench::stops(project, sample),
        Command::Bench { questions, project } => bench::run(&questions, project),
    }
}
