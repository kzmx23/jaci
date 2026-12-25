//! Ranking. A question word is worth its rarity times the best field it was found in;
//! the sum is multiplied by the share of question words that were found. Among the best,
//! a script whose whole name is made of question words goes up.
use std::collections::HashMap;

use anyhow::Result;

use crate::store::Store;
use crate::text::{Term, words};

const FIELDS: [(&str, f64); 6] = [("name", 4.0), ("head", 2.5), ("tail", 1.5), ("purpose", 1.5), ("functions", 1.0), ("task", 0.7)];
const LOOSE: f64 = 0.7;
/// How many of the best scripts are compared by name.
const SHORTLIST: usize = 60;
const NAME_BONUS: f64 = 0.3;

#[derive(Debug, Clone)]
pub struct Hit {
    pub id: i64,
    pub score: f64,
}

/// Scripts that match any of the terms, best first.
pub fn rank(store: &Store, projects: Option<&[i64]>, terms: &[Term]) -> Result<Vec<Hit>> {
    let scope = store.originals(projects)?;
    let mut totals: HashMap<i64, (f64, usize)> = HashMap::new();
    for term in terms {
        let hits = weights(store, term, &FIELDS, |id| scope.contains(&id))?;
        let rarity = rarity(scope.len(), hits.len());
        for (id, weight) in hits {
            let total = totals.entry(id).or_default();
            total.0 += weight * rarity;
            total.1 += 1;
        }
    }
    let mut out: Vec<Hit> =
        totals.into_iter().map(|(id, (sum, found))| Hit { id, score: sum * found as f64 / terms.len() as f64 }).collect();
    sort(&mut out);
    out.truncate(SHORTLIST);
    for hit in &mut out {
        hit.score *= 1.0 + NAME_BONUS * name_share(&store.name(hit.id)?, terms);
    }
    sort(&mut out);
    Ok(out)
}

fn rarity(scripts: usize, hits: usize) -> f64 {
    (1.0 + scripts as f64 / hits.max(1) as f64).ln()
}

/// Where a script says what it is for. The tail of a long description mentions too much to be compared.
const PURPOSE: [(&str, f64); 3] = [("name", 1.0), ("head", 1.0), ("purpose", 1.0)];

/// How much of a description other scripts already cover: for each script, the share of the terms found in its name,
/// the head of its description or its purpose, weighted by rarity. 1 means every word is there.
pub fn coverage(store: &Store, projects: &[i64], terms: &[Term]) -> Result<HashMap<i64, f64>> {
    let scope = store.originals(Some(projects))?;
    let mut out: HashMap<i64, f64> = HashMap::new();
    let mut whole = 0.0;
    for term in terms {
        let hits = weights(store, term, &PURPOSE, |id| scope.contains(&id))?;
        let rarity = rarity(scope.len(), hits.len());
        whole += rarity;
        for id in hits.into_keys() {
            *out.entry(id).or_default() += rarity;
        }
    }
    out.values_mut().for_each(|sum| *sum /= whole);
    Ok(out)
}

fn sort(hits: &mut [Hit]) {
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.id.cmp(&b.id)));
}

/// Share of the words of a file name that the question mentions.
fn name_share(name: &str, terms: &[Term]) -> f64 {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let words = words(stem);
    let known = words.iter().filter(|w| {
        let latin = crate::lang::ru::latin(w);
        terms.iter().any(|t| t.matches(w) || latin.as_deref().is_some_and(|l| t.matches(l)))
    });
    known.count() as f64 / words.len().max(1) as f64
}

/// The best field weight of a term for every script that has it.
fn weights(store: &Store, term: &Term, fields: &[(&str, f64)], is_in_scope: impl Fn(i64) -> bool) -> Result<HashMap<i64, f64>> {
    let mut out: HashMap<i64, f64> = HashMap::new();
    let mut query = store.db.prepare_cached("SELECT rowid FROM search WHERE search MATCH ?1")?;
    for (prefixes, factor) in [(&term.exact, 1.0), (&term.loose, LOOSE)] {
        if prefixes.is_empty() {
            continue;
        }
        let end = if term.is_number { "" } else { "*" };
        let any = prefixes.iter().map(|p| format!("\"{p}\"{end}")).collect::<Vec<_>>().join(" OR ");
        for (field, weight) in fields {
            let mut rows = query.query([format!("{field} : ({any})")])?;
            while let Some(row) = rows.next()? {
                let id = row.get(0)?;
                if is_in_scope(id) {
                    let best = out.entry(id).or_default();
                    *best = best.max(weight * factor);
                }
            }
        }
    }
    Ok(out)
}
