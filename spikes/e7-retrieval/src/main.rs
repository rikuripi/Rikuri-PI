//! Experiment E7a: what sqlite-vec and LanceDB do behind `VectorIndex`.
//! See README.md for what each command measures. Throwaway: it panics where
//! a product would answer with an error.

mod data;
mod fuse;
mod generations;
#[cfg(feature = "lancedb")]
mod lance;
mod sqlite_vec;
#[path = "../../../crates/rikuri-search/tests/vector_contract/mod.rs"]
mod vector_contract;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use data::{Flat, MODEL, UNIT, Vectors, World};
use generations::Generational;
use rikuri_search::{Item, Modality, VectorError, VectorIndex, VectorRecord};
use vector_contract::{broken_rules, files, traces};

const K: usize = 10;
const BATCH: usize = 10_000;

fn open(backend: &str, dir: &Path) -> Result<Box<dyn VectorIndex>, VectorError> {
    Ok(match backend {
        "sqlite-vec" => Box::new(Generational::<sqlite_vec::SqliteVec>::open(dir)?),
        #[cfg(feature = "lancedb")]
        "lancedb" => Box::new(Generational::<lance::Lance>::open(dir)?),
        other => panic!("no backend {other}"),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["contract", backend] => contract(backend),
        ["measure", backend, name, n] => measure(backend, name, n.parse().unwrap()),
        ["flat", name, n] => flat(name, n.parse().unwrap()),
        ["spaces", backend, n] => spaces(backend, n.parse().unwrap()),
        ["forget", backend, name, n] => forget(backend, name, n.parse().unwrap()),
        ["kill", backend, n] => kill(backend, n.parse().unwrap()),
        ["work", backend, dir, n, first] => work_until_killed(backend, Path::new(dir), n.parse().unwrap(), first.parse().unwrap()),
        ["rebuild", backend, name, n] => rebuild(backend, name, n.parse().unwrap()),
        ["fuse"] => fuse::fuse(),
        ["words", n] => fuse::words(n.parse().unwrap()),
        _ => panic!("see README.md"),
    }
}

fn contract(backend: &str) {
    let broken = broken_rules(&|dir| open(backend, dir));
    for (rule, _) in vector_contract::RULES {
        match broken.iter().find(|(name, _)| name == rule) {
            None => println!("kept    {rule}"),
            Some((_, why)) => println!("BROKEN  {rule}: {why}"),
        }
    }
    println!("{backend}: {} of {} rules broken", broken.len(), vector_contract::RULES.len());
}

/// `real` is the embedded text, `clusters` is made up. Stored and queries.
fn vectors(name: &str) -> (Vectors, Vectors) {
    match name {
        "real" => (Vectors::file(Path::new("/work/data/wiki.f32")), Vectors::file(Path::new("/work/data/wiki-queries.f32"))),
        "clusters" => (Vectors::clusters(1), Vectors::clusters(2)),
        other => panic!("no data {other}"),
    }
}

fn scratch(what: &str) -> tempfile::TempDir {
    tempfile::Builder::new().prefix(what).tempdir_in("/work/tmp").unwrap()
}

fn size(dir: &Path) -> f64 {
    files(dir).unwrap().iter().map(|f| f.metadata().unwrap().len()).sum::<u64>() as f64 / 1e6
}

fn peak_memory() -> f64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse::<f64>().unwrap() / 1e3
}

fn percentiles(mut times: Vec<Duration>) -> String {
    times.sort();
    let at = |p: f64| times[((times.len() as f64 * p) as usize).min(times.len() - 1)].as_secs_f64() * 1e3;
    format!("p50 {:.1} ms, p95 {:.1} ms, most {:.1} ms ({} queries)", at(0.5), at(0.95), at(1.0), times.len())
}

fn build(index: &mut dyn VectorIndex, w: &World, person: usize, stored: &Vectors, n: usize) -> Vec<Item> {
    let made = w.generation(person);
    index.begin(&made).unwrap();
    let mut items = Vec::with_capacity(n);
    let mut from = 0;
    while from < n {
        let to = (from + BATCH).min(n);
        let records = w.records(stored, from, to);
        items.extend(records.iter().map(|r| r.item));
        index.insert(&made, &records).unwrap();
        from = to;
    }
    index.promote(&made, 1).unwrap();
    items
}

fn ask(index: &dyn VectorIndex, w: &World, person: usize, q: &[f32], k: usize) -> Vec<Item> {
    let hits = index.search(&w.scopes[person], Modality::Text, MODEL, q, k).unwrap();
    hits.iter().map(|h| h.item).collect()
}

/// Asks the system to drop these files from its cache.
fn cool(dir: &Path) {
    for file in files(dir).unwrap() {
        let file = fs::File::open(file).unwrap();
        file.sync_all().unwrap();
        use std::os::fd::AsRawFd;
        assert_eq!(unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) }, 0);
    }
}

fn measure(backend: &str, name: &str, n: usize) {
    let (stored, asked) = vectors(name);
    assert!(stored.len() >= n, "only {} vectors", stored.len());
    let queries: Vec<_> = (0..asked.len().min(300)).map(|i| asked.get(i)).collect();
    let w = World::new(1);
    let dir = scratch("measure");
    println!("== {backend} {name} {n}");
    let mut index = open(backend, dir.path()).unwrap();
    let start = Instant::now();
    let items = build(index.as_mut(), &w, 0, &stored, n);
    println!("build {:.1} s, {:.0} MB on disk, peak memory {:.0} MB", start.elapsed().as_secs_f64(), size(dir.path()), peak_memory());
    drop(index);

    // Cold: the files out of the system's cache and the index opened anew, for each query.
    let cold = queries.iter().take(20).map(|q| {
        cool(dir.path());
        let start = Instant::now();
        let index = open(backend, dir.path()).unwrap();
        ask(index.as_ref(), &w, 0, q, K);
        start.elapsed()
    });
    println!("cold, opening included: {}", percentiles(cold.collect()));

    let mut index = open(backend, dir.path()).unwrap();
    queries.iter().take(20).for_each(|q| drop(ask(index.as_ref(), &w, 0, q, K)));
    let mut answers = vec![];
    let warm = queries.iter().map(|q| {
        let start = Instant::now();
        answers.push(ask(index.as_ref(), &w, 0, q, K));
        start.elapsed()
    });
    println!("warm: {}", percentiles(warm.collect()));

    let four: Vec<Duration> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let (w, queries, dir) = (&w, &queries, dir.path());
                s.spawn(move || {
                    let index = open(backend, dir).unwrap();
                    ask(index.as_ref(), w, 0, &queries[t], K);
                    let mine = queries.iter().skip(t).step_by(4);
                    mine.map(|q| {
                        let start = Instant::now();
                        ask(index.as_ref(), w, 0, q, K);
                        start.elapsed()
                    })
                    .collect::<Vec<_>>()
                })
            })
            .collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    println!("four at once: {}", percentiles(four));

    let numbers: HashMap<Item, usize> = items.iter().enumerate().map(|(n, i)| (*i, n)).collect();
    let exact = Flat::new(&stored, n);
    let mut found = 0;
    for (q, answer) in queries.iter().zip(&answers) {
        let right: Vec<_> = exact.nearest(q, K, 4).into_iter().map(|(n, _)| n).collect();
        found += answer.iter().filter(|i| right.contains(&numbers[i])).count();
    }
    println!("recall at {K}: {:.4}", found as f64 / (queries.len() * K) as f64);
    drop(exact);

    // A few new messages at a time, then one conversation forgotten.
    let made = w.generation(0);
    let extra = Vectors::clusters(3);
    let adds = (0..20).map(|i| {
        let records = w.records(&extra, i * 10, i * 10 + 10);
        let start = Instant::now();
        index.insert(&made, &records).unwrap();
        start.elapsed()
    });
    println!("insert 10: {}", percentiles(adds.collect()));
    let last = w.records(&extra, 1000, 1000 + UNIT);
    index.insert(&made, &last).unwrap();
    let start = Instant::now();
    index.forget(last[0].deletion_unit_id.unwrap()).unwrap();
    let forgot = start.elapsed();
    let start = Instant::now();
    index.purge().unwrap();
    println!("forget {UNIT}: {:.0} ms, purge {:.1} s, then {:.0} MB; peak memory {:.0} MB", forgot.as_secs_f64() * 1e3, start.elapsed().as_secs_f64(), size(dir.path()), peak_memory());
}

/// The same question to vectors in memory, without any index or package.
fn flat(name: &str, n: usize) {
    let (stored, asked) = vectors(name);
    let start = Instant::now();
    let exact = Flat::new(&stored, n);
    println!("== flat {name} {n}: in memory after {:.1} s, peak memory {:.0} MB", start.elapsed().as_secs_f64(), peak_memory());
    for threads in [1, 4] {
        let times = (0..asked.len().min(300)).map(|i| {
            let q = asked.get(i);
            let start = Instant::now();
            assert_eq!(exact.nearest(&q, K, threads).len(), K);
            start.elapsed()
        });
        println!("{threads} thread(s): {}", percentiles(times.collect()));
    }
}

/// Ten people: one has nine tenths of everything, one has nothing. And what
/// choosing first and filtering afterwards would give.
fn spaces(backend: &str, n: usize) {
    let (stored, asked) = vectors("real");
    let w = World::new(10);
    let small = n / 80;
    let sizes: Vec<usize> = (0..10).map(|p| match p { 0 => n - 8 * small, 9 => 0, _ => small }).collect();
    let mut starts = vec![0];
    sizes.iter().for_each(|s| starts.push(starts.last().unwrap() + s));
    println!("== {backend} {n} vectors of 10 people: {sizes:?}");
    let part = |p: usize| Vectors::File((starts[p]..starts[p + 1]).flat_map(|i| stored.get(i)).collect());
    let queries: Vec<_> = (0..100).map(|i| asked.get(i)).collect();
    let answer = |index: &dyn VectorIndex, p: usize, k| -> Vec<_> {
        queries.iter().map(|q| index.search(&w.scopes[p], Modality::Text, MODEL, q, k).unwrap()).collect()
    };
    let dir = scratch("spaces");
    let mut index = open(backend, dir.path()).unwrap();
    let mut owner: HashMap<Item, usize> = HashMap::new();
    // Each person's answers with nobody after them, to compare with later.
    let mut alone = vec![];
    for p in (0..10).rev() {
        let items = build(index.as_mut(), &w, p, &part(p), sizes[p]);
        owner.extend(items.into_iter().map(|i| (i, p)));
        alone.push((p, answer(index.as_ref(), p, K), answer(index.as_ref(), p, small + 500)));
    }
    let (mut foreign, mut changed, mut short) = (0, 0, 0);
    for (p, few, many) in &alone {
        for (k, before) in [(K, few), (small + 500, many)] {
            let now = answer(index.as_ref(), *p, k);
            changed += usize::from(&now != before);
            foreign += now.iter().flatten().filter(|h| owner[&h.item] != *p).count();
            short += now.iter().filter(|hits| hits.len() != k.min(sizes[*p])).count();
        }
    }
    println!("of another person: {foreign}; people whose answers changed: {changed}; answers shorter than they must be: {short} of {}", 2 * 10 * queries.len());
    // The control: everybody's nearest, filtered afterwards.
    let all = Flat::new(&stored, n);
    let person = |i: usize| starts.iter().rposition(|s| *s <= i).unwrap().min(8);
    let mut got = 0;
    for q in &queries {
        got += all.nearest(q, K, 4).iter().filter(|(i, _)| person(*i) == 5).count();
    }
    println!("control, filtered afterwards: person 5 gets {:.2} of {K}", got as f64 / queries.len() as f64);
}

/// Where the bytes of a forgotten unit are, step by step.
fn forget(backend: &str, name: &str, n: usize) {
    let (stored, _) = vectors(name);
    let w = World::new(1);
    let dir = scratch("forget");
    let copy = scratch("copy");
    println!("== {backend} {name} {n}");
    let mut index = open(backend, dir.path()).unwrap();
    let made = w.generation(0);
    index.begin(&made).unwrap();
    let mut gone: Vec<VectorRecord> = vec![];
    for from in (0..n).step_by(BATCH) {
        let records = w.records(&stored, from, (from + BATCH).min(n));
        if gone.is_empty() {
            gone = records[5 * UNIT..6 * UNIT].to_vec();
        }
        index.insert(&made, &records).unwrap();
    }
    index.promote(&made, 1).unwrap();
    let say = |when: &str, dir: &Path| {
        let (vectors, ids) = traces(dir, &gone).unwrap();
        let mut newest = files(dir).unwrap();
        newest.retain(|f| !f.ends_with("catalog"));
        println!("{when}: {vectors} pieces of vectors, {ids} IDs, in {} files, {:.1} MB", newest.len(), size(dir));
    };
    say("before", dir.path());
    index.forget(gone[0].deletion_unit_id.unwrap()).unwrap();
    let hits = index.search(&w.scopes[0], Modality::Text, MODEL, &gone[0].vector, 200).unwrap();
    println!("found after the forget: {}", hits.iter().filter(|h| gone.iter().any(|g| g.item == h.item)).count());
    say("after the forget", dir.path());
    copy_all(dir.path(), copy.path());
    index.purge().unwrap();
    say("after the purge", dir.path());
    say("in a copy made between the two", copy.path());
    list(dir.path(), dir.path());
}

/// The files that are left, by kind, with their age: an index file older
/// than the forget still holds codes of what was forgotten.
fn list(dir: &Path, root: &Path) {
    let mut lines: Vec<String> = files(dir).unwrap().iter().map(|f| {
        let m = f.metadata().unwrap();
        format!("  {} {} B, {:.1} s old", f.strip_prefix(root).unwrap().display(), m.len(), m.modified().unwrap().elapsed().unwrap().as_secs_f64())
    }).collect();
    lines.sort();
    lines.iter().take(20).for_each(|l| println!("{l}"));
}

fn copy_all(from: &Path, to: &Path) {
    for file in files(from).unwrap() {
        let at: PathBuf = to.join(file.strip_prefix(from).unwrap());
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::copy(file, at).unwrap();
    }
}

/// Run by `kill` as a process of its own, until it is killed. It
/// builds a new generation beside the promoted one and promotes it, then
/// adds to it, forgets that again and purges, and so on.
fn work_until_killed(backend: &str, dir: &Path, n: usize, first: u64) {
    let stored = Vectors::clusters(1);
    let w = World::new(1);
    let mut index = open(backend, dir).unwrap();
    let made = w.generation(0);
    for state in first.. {
        println!("build {state}");
        index.begin(&made).unwrap();
        for from in (0..n).step_by(500) {
            index.insert(&made, &w.records(&stored, from, from + 500)).unwrap();
        }
        println!("promote {state}");
        index.promote(&made, state).unwrap();
        println!("promoted {state}");
        for from in (n..n + 5 * UNIT).step_by(UNIT) {
            println!("insert");
            let more = w.records(&stored, from, from + UNIT);
            index.insert(&made, &more).unwrap();
            println!("forget");
            index.forget(more[0].deletion_unit_id.unwrap()).unwrap();
            println!("purge");
            index.purge().unwrap();
        }
    }
}

fn kill(backend: &str, n: usize) {
    use std::io::{BufRead, BufReader};
    const KILLS: u64 = 40;
    let dir = scratch("kill");
    let stored = Vectors::clusters(1);
    let w = World::new(1);
    let mut index = open(backend, dir.path()).unwrap();
    build(index.as_mut(), &w, 0, &stored, n);
    drop(index);
    let query = stored.get(17);
    println!("== {backend} {n}");
    let (mut good, mut state, mut during) = (0, 1, std::collections::BTreeMap::new());
    // One whole round of the child, from its first word: each kill comes
    // somewhere in it.
    let mut round = None;
    for turn in 0..=KILLS {
        let first = 100 * (turn + 1);
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["work", backend, dir.path().to_str().unwrap(), &n.to_string(), &first.to_string()])
            .stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut said = BufReader::new(child.stdout.take().unwrap()).lines().map(|l| l.unwrap());
        let mut heard = vec![said.next().unwrap()];
        let begun = Instant::now();
        match round {
            None => {
                heard.extend(said.by_ref().take_while(|l| !l.starts_with("build")));
                round = Some(begun.elapsed());
            }
            Some(round) => std::thread::sleep(Duration::mul_f64(round, ((turn * 17) % KILLS) as f64 / KILLS as f64)),
        }
        child.kill().unwrap();
        child.wait().unwrap();
        heard.extend(said);
        let last = heard.last().unwrap().split(' ').next().unwrap().to_owned();
        let reached = |word: &str| heard.iter().filter_map(|l| l.strip_prefix(word)?.parse::<u64>().ok()).next_back();
        // What must be searched: the last promoted, or the one whose
        // promotion was under way.
        let may = [reached("promoted ").unwrap_or(state), reached("promote ").unwrap_or(state)];
        let seen = open(backend, dir.path()).map(|index| {
            let now = may.iter().find(|s| index.is_current(w.space(0), Modality::Text, **s)).copied();
            (now, index.search(&w.scopes[0], Modality::Text, MODEL, &query, n + UNIT + 1).map(|h| h.len()))
        });
        // The one unit being added or forgotten may be there or not.
        let whole = matches!(&seen, Ok((Some(_), Ok(found))) if *found == n || *found == n + UNIT);
        if let Ok((Some(now), _)) = &seen {
            state = *now;
        }
        good += usize::from(whole);
        *during.entry(last.clone()).or_insert(0) += 1;
        if !whole {
            println!("BROKEN after \"{last}\", expected {may:?}: {:?}", seen.map_err(|e| e.to_string()));
        }
    }
    println!("killed during: {during:?}");
    let mut index = open(backend, dir.path()).unwrap();
    build(index.as_mut(), &w, 0, &stored, n);
    index.purge().unwrap();
    let left = fs::read_dir(dir.path()).unwrap().filter(|e| e.as_ref().unwrap().path().is_dir()).count();
    println!("opened and whole after {good} of {} kills; built once more, {left} folder(s), {:.0} MB", KILLS + 1, size(dir.path()));
}

/// Builds twice from nothing and compares every answer.
fn rebuild(backend: &str, name: &str, n: usize) {
    let (stored, asked) = vectors(name);
    let mut answers = vec![];
    for turn in 1..=2 {
        let w = World::new(1);
        let dir = scratch("rebuild");
        let mut index = open(backend, dir.path()).unwrap();
        let start = Instant::now();
        build(index.as_mut(), &w, 0, &stored, n);
        println!("== {backend} {name} {n}: build {turn}, {:.1} s", start.elapsed().as_secs_f64());
        answers.push((0..asked.len().min(300)).map(|i| ask(index.as_ref(), &w, 0, &asked.get(i), K)).collect::<Vec<_>>());
    }
    let same = answers[0].iter().zip(&answers[1]).filter(|(a, b)| a == b).count();
    let shared: usize = answers[0].iter().zip(&answers[1]).map(|(a, b)| a.iter().filter(|i| b.contains(i)).count()).sum();
    println!("the same answer to {same} of {} questions; {:.4} of the hits are the same", answers[0].len(), shared as f64 / (answers[0].len() * K) as f64);
}
