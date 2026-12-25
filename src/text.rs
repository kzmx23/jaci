//! Words, stems and query terms.
use std::collections::{BTreeMap, HashSet};

use crate::lang::{self, ru};

/// A question word: prefixes that mean the word itself and looser prefixes that come from synonyms.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Term {
    pub exact: Vec<String>,
    pub loose: Vec<String>,
    /// Numbers match whole: "2" is not the beginning of "2026".
    pub is_number: bool,
}

impl Term {
    /// Does a word of an index text belong to this term?
    pub fn matches(&self, word: &str) -> bool {
        let mut prefixes = self.exact.iter().chain(&self.loose);
        if self.is_number { prefixes.any(|p| word == p) } else { prefixes.any(|p| word.starts_with(p.as_str())) }
    }
}

/// Lowercase words of a text: runs of letters or digits, camelCase is split.
pub fn words(text: &str) -> Vec<String> {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        None,
        Lower,
        Upper,
        Digit,
    }
    let mut out = Vec::new();
    let mut word = String::new();
    let mut last = Kind::None;
    for c in text.chars() {
        let kind = if c.is_ascii_digit() {
            Kind::Digit
        } else if c.is_alphabetic() {
            if c.is_uppercase() { Kind::Upper } else { Kind::Lower }
        } else {
            Kind::None
        };
        let digit_edge = (kind == Kind::Digit) != (last == Kind::Digit);
        let camel_edge = last == Kind::Lower && kind == Kind::Upper;
        if !word.is_empty() && (kind == Kind::None || digit_edge || camel_edge) {
            out.push(std::mem::take(&mut word));
        }
        if kind != Kind::None {
            word.extend(c.to_lowercase().map(ru::fold));
        }
        last = kind;
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// A crude stem that works for inflected languages: the longer the word, the longer the dropped ending.
pub fn stem(word: &str) -> String {
    let len = word.chars().count();
    if len < 5 || word.starts_with(|c: char| c.is_ascii_digit()) {
        return word.to_string();
    }
    let cut = match len {
        5 => 1,
        6 | 7 => 2,
        8 => 3,
        _ => 4,
    };
    word.chars().take((len - cut).max(4)).collect()
}

/// Text as stored in the index: every word plus the Latin form of Cyrillic words.
pub fn index_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for word in words(text) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&word);
        if let Some(latin) = ru::latin(&word) {
            out.push(' ');
            out.push_str(&latin);
        }
    }
    out
}

/// Meaningful words of a question, each with the prefixes to look for.
pub fn query_terms(question: &str, synonyms: &BTreeMap<String, Vec<String>>) -> Vec<Term> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for word in words(question) {
        let is_number = word.starts_with(|c: char| c.is_ascii_digit());
        if (word.chars().count() < 2 && !is_number) || lang::is_stop_word(&word) {
            continue;
        }
        let stem = stem(&word);
        if !seen.insert(stem.clone()) {
            continue;
        }
        let mut loose = Vec::new();
        for (key, values) in synonyms {
            let key = normalize(key);
            if stem.starts_with(&key) || (stem.chars().count() > 3 && key.starts_with(&stem)) {
                values.iter().for_each(|v| push_forms(&mut loose, &normalize(v)));
            }
        }
        let mut exact = Vec::new();
        push_forms(&mut exact, &stem);
        out.push(Term { exact, loose, is_number });
    }
    out
}

/// A word as the index stores it: lowercase, with folded letters.
fn normalize(word: &str) -> String {
    word.chars().flat_map(char::to_lowercase).map(ru::fold).collect()
}

fn push_forms(out: &mut Vec<String>, prefix: &str) {
    out.push(prefix.to_string());
    if let Some(latin) = ru::latin(prefix).filter(|l| l.len() > 2) {
        out.push(latin);
    }
}

/// The beginning of a text with single spaces: its first `count` words.
pub fn first_words(text: &str, count: usize) -> &str {
    let end = text.match_indices(' ').nth(count - 1).map_or(text.len(), |(at, _)| at);
    &text[..end]
}

/// Shortens a text to `max` characters at a word boundary.
pub fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max.saturating_sub(1)).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end_matches([',', ';', ':', '(', '-', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_split_on_case_digits_and_punctuation() {
        assert_eq!(words("loadHTTPData_v2.py"), ["load", "httpdata", "v", "2", "py"]);
        assert_eq!(words("build-report 2026"), ["build", "report", "2026"]);
    }

    #[test]
    fn stems_are_prefixes_and_short_words_stay_whole() {
        assert_eq!(stem("card"), "card");
        assert_eq!(stem("cards"), "card");
        assert_eq!(stem("certificates"), "certific");
        assert_eq!(stem("20261225"), "20261225");
    }

    #[test]
    fn query_drops_stop_words_and_repeats_and_adds_synonyms() {
        let synonyms = BTreeMap::from([("pric".to_string(), vec!["cost".to_string()])]);
        let terms = query_terms("where is the prices script for prices", &synonyms);
        assert_eq!(terms, [Term { exact: vec!["pric".into()], loose: vec!["cost".into()], is_number: false }]);
        assert!(terms[0].matches("prices") && terms[0].matches("costs") && !terms[0].matches("pr"));
    }

    #[test]
    fn numbers_match_whole() {
        let terms = query_terms("block 2", &BTreeMap::new());
        assert!(terms[1].matches("2") && !terms[1].matches("2026"));
    }

    #[test]
    fn shorten_keeps_whole_words() {
        assert_eq!(shorten("one two three", 9), "one two…");
        assert_eq!(shorten("one", 9), "one");
    }
}
