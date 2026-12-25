//! What a script says about itself: description, how to run it, functions, options.
use crate::lang;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Meta {
    pub description: String,
    pub usage: String,
    /// Function and class names, option names and option help texts.
    pub functions: String,
}

const HEADER_LINES: usize = 25;
const MIN_DESCRIPTION: usize = 12;
const MAX_USAGE: usize = 200;
const MAX_HELP: usize = 200;

pub fn extract(extension: &str, text: &str) -> Meta {
    let text = text.trim_start_matches('\u{feff}');
    let raw = if extension == "py" { python_docstring(text) } else { None };
    let raw = raw.filter(|d| !d.trim().is_empty()).unwrap_or_else(|| leading_comment(text));
    let mut description = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if description.chars().count() < MIN_DESCRIPTION {
        description.clear();
    }
    Meta { usage: usage(&description), functions: functions(text), description }
}

/// The module docstring: the first statement of the file, if it is a triple-quoted or a plain string.
fn python_docstring(text: &str) -> Option<String> {
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        if !rest.starts_with('#') {
            break;
        }
        rest = rest.split_once('\n')?.1;
    }
    let body = rest.trim_start_matches(['r', 'R', 'u', 'U']);
    for quote in ["\"\"\"", "'''", "\"", "'"] {
        if let Some(inner) = body.strip_prefix(quote) {
            return inner.split_once(quote).map(|(doc, _)| doc.to_string());
        }
    }
    None
}

/// Comment lines at the top of the file, in the syntax of any supported language.
fn leading_comment(text: &str) -> String {
    const SKIP: [&str; 6] = ["#!", "# -*-", "@echo", "chcp", "'use strict", "\"use strict"];
    const MARKS: [&str; 11] = ["<#", "#>", "/**", "/*", "*/", "//!", "//", "::", "--", "#", "*"];
    const BLOCKS: [(&str, &str); 2] = [("<#", "#>"), ("/*", "*/")];
    let mut parts = Vec::new();
    let mut block_end = None; // inside a block comment plain lines are text, too
    for line in text.lines().take(HEADER_LINES) {
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        if block_end.is_none() {
            block_end = BLOCKS.iter().find(|(open, _)| line.starts_with(open)).map(|(_, close)| *close);
        }
        if line.is_empty() || SKIP.iter().any(|s| lower.starts_with(s)) {
            continue;
        }
        let body = if let Some(mark) = MARKS.iter().find(|m| line.starts_with(**m)) {
            line.trim_start_matches(mark).trim_start_matches(['#', '/', '*', ':'])
        } else if lower == "rem" || lower.starts_with("rem ") {
            &line[3..]
        } else if lower.starts_with(".synopsis") || lower.starts_with(".description") {
            line.split_once(' ').map_or("", |(_, tail)| tail)
        } else if block_end.is_some() {
            line
        } else {
            break;
        };
        parts.push(body.trim_end_matches("*/").trim_end_matches("#>").trim().to_string());
        if block_end.is_some_and(|close| line.ends_with(close)) {
            break;
        }
    }
    parts.retain(|p| !p.is_empty());
    parts.join(" ")
}

fn usage(description: &str) -> String {
    let starts_word = |at: usize| !description[..at].ends_with(char::is_alphanumeric);
    let find = |m: &str| description.match_indices(m).find(|(at, _)| starts_word(*at)).map(|(at, _)| at + m.len());
    let start = lang::usage_markers().filter_map(find).min();
    let Some(start) = start else { return String::new() };
    let tail = description[start..].trim_start();
    let end = tail.find(". ").unwrap_or(tail.len());
    tail[..end].chars().take(MAX_USAGE).collect::<String>().trim_end_matches('.').to_string()
}

fn functions(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        let mut line = line.trim_start();
        while let Some(rest) = ["export ", "default ", "async ", "pub ", "static "].iter().find_map(|p| line.strip_prefix(p)) {
            line = rest.trim_start();
        }
        let named = ["def ", "class ", "function ", "Function ", "fn ", "func "].iter().find_map(|k| line.strip_prefix(k));
        if let Some(name) = named {
            let end = name.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).unwrap_or(name.len());
            if end > 0 {
                out.push(&name[..end]);
            }
        }
        if let Some(option) = between_quotes(line, "add_argument(") {
            out.push(option.trim_start_matches('-'));
        }
        if let Some(help) = between_quotes(line, "help=").or_else(|| between_quotes(line, "help =")) {
            out.push(help);
        }
    }
    out.dedup();
    out.join(" ")
}

/// The quoted string that follows `anchor` in a line.
fn between_quotes<'a>(line: &'a str, anchor: &str) -> Option<&'a str> {
    let tail = line[line.find(anchor)? + anchor.len()..].trim_start().trim_start_matches(['f', 'r']);
    let quote = tail.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let body = &tail[1..];
    let end = body.find(quote).unwrap_or(body.len());
    Some(&body[..body.floor_char_boundary(end.min(MAX_HELP))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_docstring_after_shebang_and_comments() {
        let meta = extract(
            "py",
            "#!/usr/bin/env python\n# -*- coding: utf-8 -*-\n\"\"\"Load invoices.\n\nUsage: python load.py --month 5\n\"\"\"\nimport os\n",
        );
        assert_eq!(meta.description, "Load invoices. Usage: python load.py --month 5");
        assert_eq!(meta.usage, "python load.py --month 5");
    }

    #[test]
    fn comment_header_in_other_languages() {
        assert_eq!(extract("sh", "#!/bin/bash\n# Rotate old backups\nset -e\n").description, "Rotate old backups");
        assert_eq!(
            extract("js", "'use strict'\n/** Fetch product cards\n * from the catalogue */\nlet a\n").description,
            "Fetch product cards from the catalogue"
        );
        assert_eq!(extract("bat", "@echo off\nrem Start the local server\nstart x\n").description, "Start the local server");
        assert_eq!(
            extract("ps1", "<#\n.SYNOPSIS\nMoves a window to another screen\n#>\nparam()\n").description,
            "Moves a window to another screen"
        );
        assert_eq!(
            extract("ts", "/*\nReads the price list\nand prints it\n*/\nlet price = 1\n").description,
            "Reads the price list and prints it"
        );
        assert_eq!(extract("sql", "-- Monthly revenue by client\nselect 1;\n").description, "Monthly revenue by client");
    }

    #[test]
    fn code_without_header_has_no_description() {
        assert_eq!(extract("py", "import os\n# not a header\n").description, "");
        assert_eq!(extract("py", "x = 1\n").description, "");
    }

    #[test]
    fn functions_options_and_help_are_collected() {
        let text = "class Loader:\n    async def fetch_page(self): pass\nap.add_argument(\"--since\", help=\"first day to load\")\nexport function renderCard() {}\n";
        assert_eq!(extract("py", text).functions, "Loader fetch_page since first day to load renderCard");
    }

    #[test]
    fn long_help_is_cut_on_a_character_boundary() {
        let text = format!("add_argument('--x', help = 'a{}')", "é".repeat(300));
        let functions = extract("py", &text).functions;
        assert!(functions.starts_with("x aé") && functions.len() <= MAX_HELP + 2);
    }
}
