//! Compares the `/v1/search` sanitizers with the Oracle: `geocoding.query` (only the fields of the
//! ported sanitizers), `errors` and `warnings`. The type mapping comes from the aggregation of the
//! Oracle Elasticsearch, as `type_mapping_discovery.js` does.
//! Usage: compare_search_sanitize <elasticsearch url> <oracle api url>

use std::collections::BTreeMap;
use std::process::Command;

use serde_json::{Value, json};
use server::targets::TypeMapping;

const CASES: &[&str] = &[
    "text=Grand-Place", "text=Rue+Neuve+12", "text=", "", "text=%22%C2%AB+Gent+%C2%BB%22", "text=a&text=b", "text=x&size=0",
    "text=x&size=100", "text=x&size=5abc", "text=x&size=-3", "text=x&layers=coarse", "text=x&layers=address,-venue",
    "text=x&layers=foo", "text=x&layers=", "text=x&layers=venue,-venue", "text=x&sources=osm", "text=x&sources=oa",
    "text=x&sources=wof&layers=address", "text=12+x&sources=osm,wof", "text=x&sources=OSM,-oa", "text=x&foo=1&bar=2",
    "text=x&private=true", "text=x&private=1", "text=x&private=yes", "text=%E2%91%A0+Main%E2%80%8B+%F0%9F%98%80st",
    "text=x&sources=osm&layers=venue,street", "text=1+2+3", "text=x&debug=1",
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let agg = json!({ "size": 0, "aggs": { "sources": { "terms": { "field": "source", "size": 100 },
        "aggs": { "layers": { "terms": { "field": "layer", "size": 100 } } } } } });
    let out = Command::new("curl").args(["-s", &format!("{}/pelias/_search", args[1]), "-H", "content-type: application/json", "-d", &agg.to_string()]).output().unwrap();
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut counts = BTreeMap::new();
    for s in r["aggregations"]["sources"]["buckets"].as_array().unwrap() {
        for l in s["layers"]["buckets"].as_array().unwrap() {
            counts.insert((s["key"].as_str().unwrap().to_owned(), l["key"].as_str().unwrap().to_owned()), l["doc_count"].as_u64().unwrap());
        }
    }
    let tm = TypeMapping::from_counts(&counts);
    let (mut same, mut total) = (0, 0);
    for case in CASES {
        let body = Command::new("curl").args(["-s", &format!("{}/v1/search?{case}", args[2])]).output().unwrap().stdout;
        let theirs: Value = serde_json::from_slice(&body).unwrap();
        let g = &theirs["geocoding"];
        let query: Vec<(String, String)> = url_pairs(case);
        let ours = server::sanitize::search(&query, &tm, &[("focus.point.lat", "50.85"), ("focus.point.lon", "4.35")]);
        let keys = ["text", "size", "layers", "sources", "private", "lang", "querySize"];
        let pick = |m: &Value| -> BTreeMap<&str, Value> { keys.iter().filter_map(|k| m.get(*k).map(|v| (*k, v.clone()))).collect() };
        let a = (pick(&Value::Object(ours.clean.clone())), json!(ours.errors), json!(ours.warnings));
        let b = (pick(&g["query"]), g.get("errors").cloned().unwrap_or(json!([])), g.get("warnings").cloned().unwrap_or(json!([])));
        total += 1;
        if a == b {
            same += 1;
        } else {
            println!("{case}\n  ours:   {a:?}\n  oracle: {b:?}");
        }
    }
    println!("{same} of {total} same");
}

/// `a=b&c=d` with `+` and `%XX` decoded.
fn url_pairs(q: &str) -> Vec<(String, String)> {
    let dec = |s: &str| {
        let s = s.replace('+', " ");
        let b = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        String::from_utf8(out).unwrap()
    };
    q.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (dec(k), dec(v))
    }).collect()
}
