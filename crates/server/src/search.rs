//! The chain shared by `/v1/search`, `/v1/search/structured` and `/v1/autocomplete` in `routes/v1.js`:
//! query of each Partition, merge by score, `dedupe`, `distance`, `changeLanguage` and the Features.

use index::search::{self, Geo};
use index::tantivy::query::{BooleanQuery, Occur, Query};
use index::tantivy::schema::Schema;
use serde_json::{Map, Value, json};

use crate::Data;

fn f(clean: &Map<String, Value>, k: &str) -> Option<f64> {
    clean.get(k).and_then(Value::as_f64)
}

pub fn strings(clean: &Map<String, Value>, k: &str) -> Vec<String> {
    clean.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// The `boundary.rect`, `boundary.circle` and `focus.point` of the clean parameters.
pub fn geo(clean: &Map<String, Value>, focus_weight: f32, population_weight: f32, default_radius_km: f64) -> Geo {
    let rect = match (f(clean, "boundary.rect.min_lat"), f(clean, "boundary.rect.min_lon"), f(clean, "boundary.rect.max_lat"), f(clean, "boundary.rect.max_lon")) {
        (Some(s), Some(w), Some(n), Some(e)) => Some([s, w, n, e]),
        _ => None,
    };
    let circle = match (f(clean, "boundary.circle.lat"), f(clean, "boundary.circle.lon")) {
        (Some(lat), Some(lon)) => Some((lat, lon, f(clean, "boundary.circle.radius").map_or(default_radius_km, f64::round))),
        _ => None,
    };
    let focus = match (f(clean, "focus.point.lat"), f(clean, "focus.point.lon")) {
        (Some(lat), Some(lon)) => Some((lat, lon, focus_weight)),
        _ => None,
    };
    Geo { rect, circle, focus, population_weight, near_focus_km: None }
}

/// The hard filters of `pelias-query`: `sources`, `layers`, `categories`, `boundary.country`, `boundary.gid`.
pub fn filters(data: &Data, schema: &Schema, clean: &Map<String, Value>) -> Vec<Box<dyn Query>> {
    let mut out = Vec::new();
    for (k, field) in [("sources", "source"), ("layers", "layer"), ("categories", "category")] {
        let v = strings(clean, k);
        if !v.is_empty() {
            out.push(search::terms(schema, field, &v).unwrap_or_else(|| Box::new(index::tantivy::query::EmptyQuery)));
        }
    }
    // `view/boundary_country.js` matches `parent.country_a`: the ids of the WOF countries with these codes give the same Places.
    let codes = strings(clean, "boundary.country");
    if !codes.is_empty() {
        let ids: Vec<String> = data
            .admin
            .areas()
            .iter()
            .filter(|a| a.placetype == "country" && a.abbr.as_ref().is_some_and(|x| codes.iter().any(|c| c.eq_ignore_ascii_case(x))))
            .map(|a| a.id.to_string())
            .collect();
        out.push(index::reverse::parent_country(schema, &ids));
    }
    if let Some(gid) = clean.get("boundary.gid").and_then(Value::as_str) {
        out.push(index::reverse::parent_id(schema, gid));
    }
    out
}

/// The scoring clauses (all `must`), the optional clauses (`should`, they add to the score) and the filters, as one
/// query. `None` if a `must` clause has no field.
pub fn query(scoring: Vec<Option<Box<dyn Query>>>, should: Vec<Box<dyn Query>>, filters: Vec<Box<dyn Query>>) -> Option<Box<dyn Query>> {
    let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();
    for q in scoring {
        clauses.push((Occur::Must, q?));
    }
    if clauses.is_empty() {
        return None;
    }
    clauses.extend(should.into_iter().map(|q| (Occur::Should, q)));
    clauses.extend(filters.into_iter().map(|q| (Occur::Must, q)));
    Some(Box::new(BooleanQuery::new(clauses)))
}

/// The Places of the best `querySize` documents of all the Partitions, best first, with their score.
pub fn places(data: &Data, clean: &Map<String, Value>, geo: &Geo, build: impl Fn(&Schema) -> Option<Box<dyn Query>>) -> Vec<(f32, Value)> {
    let size = clean.get("querySize").and_then(Value::as_u64).unwrap_or(20) as usize;
    let mut hits = Vec::new();
    for (reader, schema) in &data.partitions {
        let Some(q) = build(schema) else { continue };
        let searcher = reader.searcher();
        for (score, a) in search::top(&searcher, q.as_ref(), geo, size).unwrap_or_default() {
            if let Ok(p) = index::place::stored(&searcher, schema, a) {
                hits.push((score, p));
            }
        }
    }
    hits.sort_by(|a, b| b.0.total_cmp(&a.0));
    hits.truncate(size);
    hits
}

/// `dedupe`, `distance('focus.point.')`, `changeLanguage` and `geojsonify` on the Places, best first.
pub fn features(data: &Data, clean: &Map<String, Value>, places: &[Value], mut extra: impl FnMut(usize, &mut Value)) -> Vec<Value> {
    let lang = crate::lang_of(clean);
    let size = clean.get("size").and_then(Value::as_u64).unwrap_or(10) as usize;
    let focus = (f(clean, "focus.point.lat"), f(clean, "focus.point.lon"));
    let mut out = Vec::new();
    for i in crate::dedupe::dedupe(places, Some(&lang.iso6393), size) {
        let mut p = places[i].clone();
        index::place::change_language(&mut p, &data.translations, &lang);
        let mut feature = index::place::feature(&p);
        if let (Some(lat), Some(lon)) = focus {
            let d = crate::geolib_distance(lat, lon, p["center"][1].as_f64().unwrap_or(0.0), p["center"][0].as_f64().unwrap_or(0.0)) / 1000.0;
            feature["properties"]["distance"] = index::place::js_numbers(&json!(d));
        }
        extra(i, &mut feature);
        out.push(feature);
    }
    out
}

/// `sanitizer/_tokenizer.js`: the complete words, and the last word when the text does not end with a space or a comma.
pub fn split_tokens(text: &str) -> (Vec<String>, Option<String>) {
    let words: Vec<String> = text.split([' ', ',', '\t', '\n']).filter(|w| !w.is_empty()).map(String::from).collect();
    if text.ends_with([' ', ',', '\t', '\n']) || words.is_empty() {
        return (words, None);
    }
    let (last, complete) = words.split_last().expect("not empty");
    (complete.to_vec(), Some(last.clone()))
}

/// The key of a name in `Data::admin_names`: its tokens after `peliasQuery`.
pub fn key(name: &str) -> String {
    analysis::analyze(analysis::Analyzer::Query, name).into_iter().map(|t| t.text).collect::<Vec<_>>().join(" ")
}

/// The Admin areas named in `text` (all the windows of 1 to 4 words, in all the languages), as a `should` clause on
/// `parent_<placetype>_id` (a simple form of the Coarse geocoder, D32).
pub fn admin_ids(data: &Data, schema: &Schema, text: &str, boost: f32) -> Option<Box<dyn Query>> {
    let words: Vec<String> = key(text).split(' ').filter(|w| !w.is_empty()).map(String::from).collect();
    let mut clauses: Vec<Box<dyn Query>> = Vec::new();
    for len in 1..=words.len().min(4) {
        for w in words.windows(len) {
            for (pt, id) in data.admin_names.get(&w.join(" ")).into_iter().flatten() {
                clauses.extend(search::terms(schema, &format!("parent_{pt}_id"), &[id.to_string()]));
            }
        }
    }
    search::any(clauses).map(|q| Box::new(index::tantivy::query::BoostQuery::new(q, boost)) as Box<dyn Query>)
}

/// The parts of a search text. shortcut: a few rules in place of libpostal and the Parser (D9); port them next.
#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    /// The text before the first comma.
    pub name: String,
    pub housenumber: Option<String>,
    pub street: Option<String>,
    pub postcode: Option<String>,
    /// The words after the first comma, except the postcode.
    pub admin: Vec<String>,
}

fn is_housenumber(w: &str) -> bool {
    let digits = w.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && digits <= 5 && w[digits..].chars().all(|c| c.is_alphabetic() || c == '-' || c == '/') && w.len() - digits <= 2
}

pub fn parse(text: &str) -> Parsed {
    let (head, tail) = text.split_once(',').unwrap_or((text, ""));
    let mut p = Parsed { name: head.trim().to_owned(), ..Parsed::default() };
    let words: Vec<&str> = head.split_whitespace().collect();
    if words.len() > 1 {
        // "12 Rue X" (first) or "Rue X 12" (last, as in Belgium).
        if is_housenumber(words[0]) {
            p.housenumber = Some(words[0].into());
            p.street = Some(words[1..].join(" "));
        } else if is_housenumber(words[words.len() - 1]) {
            p.housenumber = Some(words[words.len() - 1].into());
            p.street = Some(words[..words.len() - 1].join(" "));
        }
    }
    for w in tail.split([' ', ',']).filter(|w| !w.is_empty()) {
        if p.postcode.is_none() && w.len() >= 4 && w.len() <= 5 && w.chars().all(|c| c.is_ascii_digit()) {
            p.postcode = Some(w.into());
        } else {
            p.admin.push(w.into());
        }
    }
    p
}

/// `controller/libpostal.js`: the libpostal parse as `parsed_text`, and the parts for `text_query`.
/// `None` when the model is not loaded, the parse is empty, or a label comes twice (Pelias discards the parse).
/// shortcut: no `RECAST_LABELS` (zoo) and no ISO2 to ISO3 country; add them if a test needs them.
#[cfg(feature = "libpostal")]
pub fn libpostal(text: &str) -> Option<(Parsed, Map<String, Value>)> {
    let mut r = postal::parse(text)?;
    if r.is_empty() || r.iter().enumerate().any(|(i, (l, _))| r[..i].iter().any(|(m, _)| m == l)) {
        return None;
    }
    patch(&mut r);
    const MAPPING: [(&str, &str); 13] = [
        ("island", "island"), ("category", "category"), ("house", "query"), ("house_number", "housenumber"), ("road", "street"),
        ("suburb", "neighbourhood"), ("city_district", "borough"), ("city", "city"), ("state_district", "county"),
        ("state", "state"), ("postcode", "postalcode"), ("country", "country"), ("unit", "unit"),
    ];
    let mut t = Map::new();
    for (l, v) in &r {
        if let Some((_, k)) = MAPPING.iter().find(|(m, _)| m == l) {
            t.insert((*k).into(), json!(v));
        }
    }
    let get = |k: &str| t.get(k).and_then(Value::as_str).map(String::from);
    let mut p = Parsed { housenumber: get("housenumber"), street: get("street"), postcode: get("postalcode"), ..Parsed::default() };
    let mut admin: Vec<String> = ["neighbourhood", "borough", "city", "county", "state", "country"].iter().filter_map(|k| get(k)).collect();
    // The name to search: the venue, else the street without a number, else the most granular Admin area.
    p.name = match (get("query"), &p.street, &p.housenumber) {
        (Some(q), _, _) => q,
        (None, Some(st), None) => st.clone(),
        (None, None, _) if !admin.is_empty() => admin.remove(0),
        _ => String::new(),
    };
    p.admin = admin;
    Some((p, t))
}

/// `patchBuggyResponses` of `controller/libpostal.js`.
#[cfg(feature = "libpostal")]
fn patch(r: &mut Vec<(String, String)>) {
    if let [(l, v)] = r.as_mut_slice()
        && !v.is_empty()
        && v.chars().all(|c| c.is_ascii_digit())
    {
        *l = "house".into();
        return;
    }
    const DIAGONALS: [&str; 4] = ["ne", "nw", "se", "sw"];
    if r.len() > 1
        && let Some(i) = r.iter().position(|(l, _)| l == "road")
        && i + 1 < r.len()
        && [&r[i].1, &r[i + 1].1].iter().any(|v| v.len() == 2 && DIAGONALS.contains(&v.to_lowercase().as_str()))
    {
        let next = r.remove(i + 1).1;
        r[i].1 = format!("{} {next}", r[i].1);
    }
    if !r.iter().any(|(l, _)| l == "unit")
        && let Some(i) = r.iter().position(|(l, _)| l == "house_number")
        && let [unit, number] = r[i].1.trim().trim_matches('/').split('/').collect::<Vec<_>>().as_slice()
    {
        let (unit, number) = (unit.trim().to_owned(), number.trim().to_owned());
        r[i].1 = number;
        r.push(("unit".into(), unit));
    }
}

impl Parsed {
    /// `clean.parsed_text` with the names of libpostal: `query`, `housenumber`, `street`, `postalcode`, `city`.
    /// shortcut: all the Admin words go to `city`; the Parser port will give each its placetype.
    pub fn json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        match (&self.housenumber, &self.street) {
            (Some(h), Some(st)) => {
                m.insert("housenumber".into(), json!(h));
                m.insert("street".into(), json!(st));
            }
            _ if !self.name.is_empty() => {
                m.insert("query".into(), json!(self.name));
            }
            _ => {}
        }
        if let Some(z) = &self.postcode {
            m.insert("postalcode".into(), json!(z));
        }
        if !self.admin.is_empty() {
            m.insert("city".into(), json!(self.admin.join(" ")));
        }
        m
    }
}

/// `middleware/confidenceScoreFallback.js`. It executes for each query type: its test reads `res.meta.queryType`,
/// which the controller never sets (D33). Thus it gives the `confidence` of all the search results.
pub fn fallback_confidence(parsed_text: Option<&Map<String, Value>>, layer: &str) -> f64 {
    const RULES: [(&[&str], &[&str], &[&str]); 10] = [
        (&[], &["query"], &["venue"]),
        (&["query"], &["housenumber", "street"], &["address"]),
        (&["query", "housenumber"], &["street"], &["street"]),
        (&["query", "housenumber", "street"], &["postalcode"], &["postalcode"]),
        (&["query", "housenumber", "street", "postalcode"], &["neighbourhood"], &["neighbourhood"]),
        (&["query", "housenumber", "street", "postalcode", "neighbourhood"], &["borough"], &["borough"]),
        (&["query", "housenumber", "street", "postalcode", "neighbourhood", "borough"], &["city"], &["borough", "locality", "localadmin"]),
        (&["query", "housenumber", "street", "postalcode", "neighbourhood", "borough", "city"], &["county"], &["county"]),
        (&["query", "housenumber", "street", "postalcode", "neighbourhood", "borough", "city", "county"], &["state"], &["region"]),
        (&["query", "housenumber", "street", "postalcode", "neighbourhood", "borough", "city", "county", "state"], &["country"], &["country"]),
    ];
    let Some(t) = parsed_text else { return 0.1 };
    let set = |k: &&str| t.get(*k).is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()));
    let fallback = RULES.iter().any(|(not, yes, layers)| !not.iter().any(set) && yes.iter().all(set) && !layers.contains(&layer));
    if !fallback {
        return 1.0;
    }
    match layer {
        "venue" | "address" | "street" | "postalcode" => 0.8,
        "localadmin" | "locality" | "borough" | "neighbourhood" => 0.6,
        "macrocounty" | "county" => 0.4,
        "region" => 0.3,
        _ => 0.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        assert_eq!(split_tokens("grand pl"), (vec!["grand".into()], Some("pl".into())));
        assert_eq!(split_tokens("grand place "), (vec!["grand".into(), "place".into()], None));
        assert_eq!(split_tokens("a,b"), (vec!["a".into()], Some("b".into())));
    }

    #[test]
    fn parse_texts() {
        let p = parse("Rue de la Loi 16, 1000 Bruxelles");
        assert_eq!((p.housenumber.as_deref(), p.street.as_deref(), p.postcode.as_deref()), (Some("16"), Some("Rue de la Loi"), Some("1000")));
        assert_eq!(p.admin, ["Bruxelles"]);
        let p = parse("12b Grote Markt");
        assert_eq!((p.housenumber.as_deref(), p.street.as_deref()), (Some("12b"), Some("Grote Markt")));
        assert_eq!(parse("Atomium").housenumber, None);
    }
}

#[cfg(all(test, feature = "libpostal"))]
mod libpostal_tests {
    #[test]
    fn patches() {
        let mut r = vec![("house_number".to_string(), "7".to_string())];
        super::patch(&mut r);
        assert_eq!(r[0].0, "house");
        let mut r = vec![("house_number".to_string(), "4/12".to_string()), ("road".to_string(), "main st".to_string()), ("suburb".to_string(), "ne".to_string())];
        super::patch(&mut r);
        assert_eq!(r, [("house_number", "12"), ("road", "main st ne"), ("unit", "4")].map(|(a, b)| (a.to_string(), b.to_string())));
    }
}
