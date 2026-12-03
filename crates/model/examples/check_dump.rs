//! Converts each line of an Oracle dump (NDJSON on stdin) to a Place and counts the results.
//! Usage: zstd -dc dump.ndjson.zst | cargo run --release -p model --example check_dump

use std::collections::BTreeMap;
use std::io::{BufRead, stdin};

use model::Place;

fn main() {
    let mut ok: BTreeMap<String, u64> = BTreeMap::new();
    let mut errors: BTreeMap<String, (u64, String)> = BTreeMap::new();
    for line in stdin().lock().lines() {
        let line = line.expect("read stdin");
        match Place::from_pelias_json(&line) {
            Ok(p) => *ok.entry(format!("{}:{}", p.gid.source, p.gid.layer)).or_default() += 1,
            Err(e) => {
                // Group by message without the gid, keep one full example.
                let msg = e.to_string();
                let kind = msg.split_once(": ").map_or(msg.as_str(), |(_, k)| k).to_owned();
                errors.entry(kind).or_insert((0, msg)).0 += 1;
            }
        }
    }
    println!("ok: {}", ok.values().sum::<u64>());
    for (k, n) in &ok {
        println!("  {k}: {n}");
    }
    println!("errors: {}", errors.values().map(|(n, _)| n).sum::<u64>());
    for (kind, (n, example)) in &errors {
        println!("  {n} × {kind}\n      e.g. {example}");
    }
}
