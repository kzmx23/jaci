---
title: Ranking and similarity
type: explanation
audience: developer
sources:
  - src/search.rs:24 # pub fn rank(
  - src/search.rs:11 # const FIELDS
  - src/search.rs:47 # fn rarity(
  - src/search.rs:56 # pub fn coverage(
  - src/text.rs:91 # pub fn query_terms(
  - src/text.rs:60 # pub fn stem(
  - src/sketch.rs:10 # pub fn of(
  - src/sketch.rs:20 # pub fn similarity(
  - src/lang/ru.rs:61 # pub fn latin
status: reviewed
---

# Ranking and similarity

Two questions, two measures: "which script answers these words?" and "is this new script a repetition?".

## From words to terms

1. A text is split into runs of letters and digits; `camelCase` is split too. Letters become lower-case.
2. Words without meaning are dropped: "the", "where", "script" and the like, in English and Russian.
3. The ending is cut: one character of a 5-letter word, up to four of a word of 9 letters and more. Search goes by the beginning of a word. This crude rule works for inflected languages and needs no dictionary.
4. Numbers are compared as a whole: "2" does not find "2026".
5. A Russian word is indexed twice, as written and in Latin letters. A Russian question finds a file whose name is a Russian word in Latin letters. The price: a short Russian word may also catch the beginning of an English one.
6. Synonyms of the project add looser beginnings.

## Score of a search

For every term:

> rarity × weight of the best field

- **Rarity** is ln(1 + scripts / scripts with the term). A word that is everywhere is worth little.
- **Weight** depends on the field:

| Field | Weight |
|---|---|
| file name | 4.0 |
| first 25 words of the description | 2.5 |
| the rest of the description | 1.5 |
| purpose from a registry | 1.5 |
| names of functions and options, help texts | 1.0 |
| task from a registry | 0.7 |

A match by synonym is multiplied by 0.7. One term counts once, in its best field: long descriptions get no advantage.

The sum is multiplied by the share of terms that were found. A script that has all the words beats one that repeats a single rare word.

Then the best 60 are compared by name. The score grows by up to 30 % when the words of the file name are in the question.

At the end scripts with the same file name are joined. The newest one is shown if it scores at least 95 % of the best.

## Is it a repetition?

**Same text.** All sequences of 5 words are hashed, the 128 smallest hashes are the fingerprint. The share of common hashes estimates the share of common sequences, with an error of about 9 %. It survives renames and small edits. Texts with fewer than 32 hashes are not compared. The limit is 0.5.

**Same purpose.** The first 25 words of the new description, without the command, become terms. For an existing script the covered share is counted, weighted by rarity, in its name, the head of its description and its purpose. The limit is 0.85, with at least 5 terms.

The limits were chosen on the history of a real project with `jaci stops`: 55 of 415 scripts would have been stopped, about 6 of them without need.

## How to change it

1. Save the numbers of `jaci bench` and `jaci stops`.
2. Change one thing.
3. Compare. A gain on a few questions that you know by heart is not a gain: keep a set of questions that you did not use for tuning.
4. If the change touches `extract.rs` or the words of the index, raise `SCHEMA` in `store.rs`.
