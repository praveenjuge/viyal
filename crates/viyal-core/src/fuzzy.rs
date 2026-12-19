//! Typo-tolerant search: when a word matches nothing, try the library's words that are one or
//! two edits away (`arow` → `arrow`).

use std::collections::HashSet;

use rusqlite::Connection;

pub struct Vocab {
    words: Vec<String>,
}

impl Vocab {
    pub fn load(conn: &Connection) -> rusqlite::Result<Self> {
        let mut stmt = conn.prepare("SELECT name FROM icons WHERE deleted_at IS NULL UNION SELECT name FROM tags")?;
        let mut set = HashSet::new();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for name in rows {
            for w in crate::synonyms::words(&name?) {
                if w.len() >= 3 {
                    set.insert(w);
                }
            }
        }
        let mut words: Vec<String> = set.into_iter().collect();
        words.sort_unstable();
        Ok(Self { words })
    }

    /// Library words within the allowed edit distance of `word`, closest first, at most 8.
    pub fn near(&self, word: &str) -> Vec<String> {
        let max = if word.chars().count() >= 6 { 2 } else { 1 };
        let mut hits: Vec<(usize, &String)> = self
            .words
            .iter()
            .filter(|w| w.len().abs_diff(word.len()) <= max)
            .filter_map(|w| {
                let d = distance(word, w, max)?;
                Some((d, w))
            })
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        hits.into_iter().take(8).map(|(_, w)| w.clone()).collect()
    }
}

/// Optimal string alignment distance (insert, delete, substitute, swap neighbours), or `None`
/// once it exceeds `max`.
pub fn distance(a: &str, b: &str, max: usize) -> Option<usize> {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > max {
        return None;
    }
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            row_min = row_min.min(v);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    let d = prev[m];
    (d <= max).then_some(d)
}
