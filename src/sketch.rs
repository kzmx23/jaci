//! Content similarity: a small fingerprint of a file that survives renames and small edits.
use xxhash_rust::xxh3::xxh3_64;

/// Fingerprint length. The error of the estimate is about 1/sqrt(SIZE).
const SIZE: usize = 128;
/// Words per shingle.
const WINDOW: usize = 5;

/// The smallest hashes of all word sequences of the text, sorted.
pub fn of(text: &str) -> Vec<u32> {
    let words = crate::text::words(text);
    let mut hashes: Vec<u32> = words.windows(WINDOW).map(|w| (xxh3_64(w.join(" ").as_bytes()) >> 32) as u32).collect();
    hashes.sort_unstable();
    hashes.dedup();
    hashes.truncate(SIZE);
    hashes
}

/// Estimated share of common word sequences, 0 to 1. Texts too short to judge give 0.
pub fn similarity(a: &[u32], b: &[u32]) -> f64 {
    if a.len().min(b.len()) < SIZE / 4 {
        return 0.0;
    }
    let (mut i, mut j, mut seen, mut common) = (0, 0, 0, 0);
    let limit = SIZE.min(a.len().max(b.len()));
    while seen < limit && i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                common += 1;
                i += 1;
                j += 1;
            }
        }
        seen += 1;
    }
    common as f64 / limit as f64
}

pub fn to_bytes(sketch: &[u32]) -> Vec<u8> {
    sketch.iter().flat_map(|h| h.to_le_bytes()).collect()
}

pub fn from_bytes(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(from: usize, to: usize) -> String {
        (from..to).map(|n| format!("value_{n} = read(source, {n}) + offset\n")).collect()
    }

    #[test]
    fn edited_copy_is_similar_and_other_code_is_not() {
        let original = of(&program(0, 200));
        let edited = of(&(program(0, 180) + &program(900, 920)));
        let other = of(&program(1000, 1200).replace("read", "fetch").replace("offset", "shift"));
        assert!(similarity(&original, &original) > 0.99);
        assert!(similarity(&original, &edited) > 0.6);
        assert!(similarity(&original, &other) < 0.2);
    }

    #[test]
    fn short_texts_are_not_judged() {
        let short = of("print the sum of two numbers");
        assert_eq!(similarity(&short, &short), 0.0);
    }

    #[test]
    fn bytes_round_trip() {
        let sketch = of(&program(0, 50));
        assert_eq!(from_bytes(&to_bytes(&sketch)), sketch);
    }
}
