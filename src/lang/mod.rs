//! Language knowledge. Everything that depends on a natural language lives here.
pub mod en;
pub mod ru;

/// Words that carry no meaning in a question.
pub fn is_stop_word(word: &str) -> bool {
    en::STOP_WORDS.contains(&word) || ru::STOP_WORDS.contains(&word)
}

/// Markers that introduce a "how to run" line in a script description.
pub fn usage_markers() -> impl Iterator<Item = &'static str> {
    en::USAGE_MARKERS.iter().chain(ru::USAGE_MARKERS).copied()
}
