//! The chain shared by `/v1/search`, `/v1/search/structured` and `/v1/autocomplete` in `routes/v1.js`:
//! query of each Partition, merge by score, `dedupe`, `distance`, `changeLanguage` and the Features.

use analysis::Analyzer;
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
    Geo { rect, circle, focus, population_weight }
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

/// The scoring clauses (all `must`) plus the filters, as one query. `None` if a clause has no field.
pub fn query(scoring: Vec<Option<Box<dyn Query>>>, filters: Vec<Box<dyn Query>>) -> Option<Box<dyn Query>> {
    let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();
    for q in scoring {
        clauses.push((Occur::Must, q?));
    }
    if clauses.is_empty() {
        return None;
    }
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

/// A word in a name or in an Admin area (`phrase_first_tokens_only` with `admin_multi_match_first`, simplified).
pub fn word_in_name_or_admin(schema: &Schema, word: &str) -> Option<Box<dyn Query>> {
    let mut any = vec![search::match_all(schema, "phrase_default", Analyzer::Query, word, 1.0)?];
    for pt in index::PLACETYPES {
        any.extend(search::match_all(schema, &format!("parent_{pt}"), Analyzer::Admin, word, 1.0));
    }
    search::any(any)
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
}
