//! Search synonyms: a bundled list, plus words Iconify sets attach to their icons.

use std::collections::BTreeSet;

use rusqlite::{Connection, params};

/// `term: synonym, synonym…` — searching any synonym finds icons named with the term.
const BUNDLED: &str = include_str!("synonyms.txt");

pub fn bundled_pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUNDLED.lines().filter_map(|l| l.split_once(':')).flat_map(|(term, syns)| {
        let term = term.trim();
        syns.split(',').map(str::trim).filter(|s| !s.is_empty()).map(move |s| (term, s))
    })
}

pub fn seed(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("INSERT OR IGNORE INTO synonyms (term, synonym) VALUES (?1, ?2)")?;
    for (term, syn) in bundled_pairs() {
        stmt.execute(params![term, syn])?;
        // Make the relation two-way so `delete` also finds `trash` and `trash` finds `delete`.
        stmt.execute(params![syn, term])?;
    }
    Ok(())
}

/// Space-separated synonyms for every word in `name`, for the FTS `synonyms` column.
pub fn for_name(conn: &Connection, name: &str) -> rusqlite::Result<String> {
    let mut stmt = conn.prepare_cached("SELECT synonym FROM synonyms WHERE term = ?1")?;
    let mut out = BTreeSet::new();
    for word in words(name) {
        let rows = stmt.query_map([word], |r| r.get::<_, String>(0))?;
        for s in rows {
            out.insert(s?);
        }
    }
    Ok(out.into_iter().collect::<Vec<_>>().join(" "))
}

/// Lower-cased words of a name, split on anything that isn't a letter or digit.
pub fn words(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase)
}
