//! Whether vectors find what words do not: SciFact, claims about abstracts,
//! where people marked which abstract answers which claim.

use std::collections::HashMap;
use std::fs;

use rusqlite::{Connection, params};

use crate::data::{Flat, Vectors};

/// `text.tsv`: number of the abstract, text. `claims.tsv`: claim, numbers of
/// the abstracts that answer it. Both in the order of the `.f32` files.
pub fn fuse() {
    let read = |name: &str| fs::read_to_string(format!("/work/data/{name}")).unwrap();
    let texts = read("scifact-texts.tsv");
    let texts: Vec<(&str, &str)> = texts.lines().map(|l| l.split_once('\t').unwrap()).collect();
    let claims = read("scifact-claims.tsv");
    let claims: Vec<(&str, Vec<&str>)> = claims.lines().map(|l| {
        let (claim, answers) = l.split_once('\t').unwrap();
        (claim, answers.split(' ').collect())
    }).collect();
    let stored = Vectors::file("/work/data/scifact-texts.f32".as_ref());
    let asked = Vectors::file("/work/data/scifact-claims.f32".as_ref());
    assert_eq!((stored.len(), asked.len()), (texts.len(), claims.len()));
    let flat = Flat::new(&stored, texts.len());

    let db = Connection::open_in_memory().unwrap();
    // As crates/rikuri-search does it.
    db.execute_batch("CREATE VIRTUAL TABLE t USING fts5(text, tokenize = 'porter unicode61 remove_diacritics 2')").unwrap();
    for (n, (_, text)) in texts.iter().enumerate() {
        db.execute("INSERT INTO t(rowid, text) VALUES (?1, ?2)", params![n as i64, text]).unwrap();
    }
    let words = |claim: &str, with: &str| -> Vec<usize> {
        let quoted: Vec<String> = claim.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| format!("\"{w}\"")).collect();
        let mut found = db.prepare_cached("SELECT rowid FROM t WHERE t MATCH ?1 ORDER BY bm25(t), rowid LIMIT 100").unwrap();
        let rows = found.query_map([quoted.join(with)], |r| r.get::<_, i64>(0)).unwrap();
        rows.map(|r| r.unwrap() as usize).collect()
    };
    // Reciprocal rank fusion, with the usual 60.
    let fused = |lists: &[&Vec<usize>]| -> Vec<usize> {
        let mut score: HashMap<usize, f64> = HashMap::new();
        for list in lists {
            for (rank, n) in list.iter().enumerate() {
                *score.entry(*n).or_default() += 1.0 / (61.0 + rank as f64);
            }
        }
        let mut all: Vec<_> = score.into_iter().collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        all.into_iter().map(|(n, _)| n).collect()
    };
    let mut table: Vec<(&str, [usize; 3])> = ["words, all of them (as Rikuri today)", "words, any of them", "vectors", "any word and vectors, fused"].map(|n| (n, [0; 3])).into();
    let mut only = (0, 0);
    for (n, (claim, answers)) in claims.iter().enumerate() {
        let every = words(claim, " ");
        let any = words(claim, " OR ");
        let near: Vec<usize> = flat.nearest(&asked.get(n), 100, 4).into_iter().map(|(n, _)| n).collect();
        let both = fused(&[&any, &near]);
        let hit = |list: &Vec<usize>, k: usize| list.iter().take(k).any(|n| answers.contains(&texts[*n].0));
        for ((_, counts), list) in table.iter_mut().zip([&every, &any, &near, &both]) {
            for (count, k) in counts.iter_mut().zip([1, 5, 10]) {
                *count += usize::from(hit(list, k));
            }
        }
        only.0 += usize::from(hit(&near, 10) && !hit(&any, 10));
        only.1 += usize::from(hit(&any, 10) && !hit(&near, 10));
    }
    println!("== {} claims, {} abstracts: an answer among the first 1, 5, 10", claims.len(), texts.len());
    for (name, counts) in table {
        let share = counts.map(|c| format!("{:.3}", c as f64 / claims.len() as f64));
        println!("{name}: {}", share.join(", "));
    }
    println!("among the first 10 by vectors and not by any word: {}; the other way round: {}", only.0, only.1);
}

/// How long the word search takes, as crates/rikuri-search has it: FTS5 in
/// memory. Beyond 100,000 texts they come again.
pub fn words(n: usize) {
    use std::time::Instant;
    let read = |name: &str| fs::read_to_string(format!("/work/data/{name}.tsv")).unwrap();
    let (texts, asked) = (read("wiki"), read("wiki-queries"));
    let start = Instant::now();
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE VIRTUAL TABLE t USING fts5(text, content='', tokenize = 'porter unicode61 remove_diacritics 2')").unwrap();
    let tx = db.transaction().unwrap();
    for (i, text) in texts.lines().cycle().take(n).enumerate() {
        tx.prepare_cached("INSERT INTO t(rowid, text) VALUES (?1, ?2)").unwrap().execute(params![i as i64, text]).unwrap();
    }
    tx.commit().unwrap();
    println!("== words, {n} texts: indexed in {:.1} s, peak memory {:.0} MB", start.elapsed().as_secs_f64(), crate::peak_memory());
    for (name, with, most) in [("all of a sentence", " ", usize::MAX), ("any of a sentence", " OR ", usize::MAX), ("any of its first 5", " OR ", 5)] {
        let mut find = db.prepare("SELECT rowid FROM t WHERE t MATCH ?1 ORDER BY bm25(t), rowid LIMIT 10").unwrap();
        let times = asked.lines().take(300).map(|q| {
            let quoted: Vec<String> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(most).map(|w| format!("\"{w}\"")).collect();
            let start = Instant::now();
            find.query_map([quoted.join(with)], |r| r.get::<_, i64>(0)).unwrap().for_each(|r| assert!(r.is_ok()));
            start.elapsed()
        });
        println!("{name}: {}", crate::percentiles(times.collect()));
    }
}
