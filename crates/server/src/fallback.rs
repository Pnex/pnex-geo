//! `FallbackQuery` of `pelias-query` with `trimByGranularity` of `pelias/api`: one clause per layer, from the most
//! granular. Pelias executes all the clauses in one query and keeps the most granular layer of the results.
//! Here each clause executes alone, in the order of `trimByGranularity`, and the first one with results wins.
//! shortcut: a match that Pelias ranks out of its `querySize` first results is kept here; no test shows a difference.

use analysis::Analyzer;
use index::search::{self as q, Geo};
use index::tantivy::query::Query;
use index::tantivy::schema::Schema;
use serde_json::{Map, Value};

use crate::{Data, search};

/// The layers of `trimByGranularity`, most granular first.
const LAYERS: [&str; 14] = [
    "venue", "address", "street", "neighbourhood", "borough", "postalcode", "locality", "localadmin", "county", "macrocounty",
    "region", "macroregion", "dependency", "country",
];

/// The `parsed_text` key of each Admin input, and the `parent` fields of its `addSec*` clause.
const SECONDARY: [(&str, &[&str]); 6] = [
    ("neighbourhood", &["neighbourhood"]),
    ("borough", &["borough"]),
    ("city", &["locality", "localadmin"]),
    ("county", &["county", "macrocounty"]),
    ("state", &["region", "macroregion"]),
    ("country", &["country", "dependency"]),
];

/// `getQuery` of `query/search.js`: the Fallback query executes with a street, or a postcode alone or with Admin areas.
pub fn applies(t: &Map<String, Value>) -> bool {
    let set = |k: &str| t.contains_key(k);
    let admin = ["neighbourhood", "borough", "city", "county", "state", "country"];
    set("street") || (set("postalcode") && !["query", "category", "housenumber"].iter().any(|k| set(k)))
        || (set("postalcode") && admin.iter().any(|k| set(k)))
}

/// libpostal found only Admin areas: Placeholder answers in Pelias. shortcut: the Admin clauses in one query, in
/// place of the Placeholder index; port Placeholder (`run.md` §7) for its ranking.
pub fn admin_only(t: &Map<String, Value>) -> bool {
    !t.is_empty() && t.keys().all(|k| SECONDARY.iter().any(|(s, _)| s == k))
}

/// The Places of the most granular layer that matches. `None` if no clause matches.
pub fn places(data: &Data, clean: &Map<String, Value>, t: &Map<String, Value>, geo: &Geo) -> Option<Vec<(f32, Value)>> {
    let levels: Vec<Vec<&str>> = LAYERS.iter().map(|l| vec![*l]).collect();
    cascade(data, clean, t, geo, &levels)
}

/// `StructuredFallbackQuery` with `trimByGranularityStructured`: its layer order, a house number without a street,
/// and `locality` also as a `borough` when the request has no borough.
pub fn structured_places(data: &Data, clean: &Map<String, Value>, t: &Map<String, Value>, geo: &Geo) -> Vec<(f32, Value)> {
    let city = if t.contains_key("borough") { vec!["borough", "locality"] } else { vec!["borough", "locality", "locality_as_borough"] };
    let levels = vec![
        vec!["venue"],
        vec!["address", "housenumber"],
        vec!["street"],
        vec!["postalcode_structured"],
        vec!["neighbourhood"],
        city,
        vec!["localadmin"],
        vec!["county"],
        vec!["macrocounty"],
        vec!["region"],
        vec!["macroregion"],
        vec!["country"],
        vec!["dependency"],
    ];
    cascade(data, clean, t, geo, &levels).unwrap_or_default()
}

/// The first level whose clauses (one query) give results.
fn cascade(data: &Data, clean: &Map<String, Value>, t: &Map<String, Value>, geo: &Geo, levels: &[Vec<&str>]) -> Option<Vec<(f32, Value)>> {
    levels.iter().find_map(|level| {
        let hits = search::places(data, clean, geo, |schema| q::any(level.iter().filter_map(|l| clause(data, schema, clean, t, l)).collect()));
        (!hits.is_empty()).then_some(hits)
    })
}

/// `searchWithIdsShouldExecute`: a street, and no venue name or category.
pub fn with_ids_applies(t: &Map<String, Value>) -> bool {
    t.contains_key("street") && !t.contains_key("query") && !t.contains_key("category")
}

/// `address_search_using_ids`: the address, else the street, with a parent among the Admin areas named in the text.
/// The ids come from `Data::admin_names` in place of Placeholder, in the first granularity band with an id.
pub fn with_ids(data: &Data, clean: &Map<String, Value>, t: &Map<String, Value>, geo: &Geo) -> Option<Vec<(f32, Value)>> {
    const BAND: [&str; 8] = ["neighbourhood", "borough", "locality", "localadmin", "region", "macroregion", "dependency", "country"];
    let named: Vec<(String, i64)> = SECONDARY
        .iter()
        .filter_map(|(k, _)| t.get(*k).and_then(Value::as_str))
        .flat_map(|v| data.admin_names.get(&search::key(v)).cloned().unwrap_or_default())
        .collect();
    let has = |pts: &[&str]| named.iter().any(|(pt, _)| pts.contains(&pt.as_str()));
    // The band of `locality` also takes `macrocounty`. No id: no filter, as Pelias when Placeholder finds nothing.
    let band: Option<Vec<&str>> = if has(&BAND) {
        Some(BAND.iter().copied().chain(["macrocounty"]).collect())
    } else if has(&["county", "macrocounty"]) {
        Some(vec!["county", "macrocounty"])
    } else {
        None
    };
    ["address", "street"].iter().find_map(|layer| {
        let hits = search::places(data, clean, geo, |schema| {
            let mut filters = search::filters(data, schema, clean);
            if let Some(band) = &band {
                let ids = named.iter().filter(|(pt, _)| band.contains(&pt.as_str()));
                filters.push(q::any(ids.filter_map(|(pt, id)| q::terms(schema, &format!("parent_{pt}_id"), &[id.to_string()])).collect())?);
            }
            let get = |k: &str| t.get(k).and_then(Value::as_str);
            let phrase = |field: &str, analyzer, v: &str, slop| q::phrase(schema, field, analyzer, v, slop, 1.0);
            let mut must = vec![phrase("address_street", Analyzer::Query, get("street")?, 4)];
            let mut should = Vec::new();
            if *layer == "address" {
                must.push(phrase("address_number", Analyzer::Housenumber, get("housenumber")?, 0));
                if let Some(unit) = get("unit") {
                    must.push(phrase("address_unit", Analyzer::Unit, unit, 0));
                }
                should.extend(get("postalcode").and_then(|z| phrase("address_zip", Analyzer::Zip, z, 0)));
                should.extend(phrase("phrase_default", Analyzer::Query, get("housenumber")?, 0));
            }
            filters.push(q::terms(schema, "layer", &[(*layer).to_owned()])?);
            search::query(must, should, filters)
        });
        (!hits.is_empty()).then_some(hits)
    })
}

/// All the Admin clauses in one query (see `admin_only`).
pub fn admin_places(data: &Data, clean: &Map<String, Value>, t: &Map<String, Value>, geo: &Geo) -> Vec<(f32, Value)> {
    search::places(data, clean, geo, |schema| {
        q::any(LAYERS[3..].iter().filter_map(|layer| clause(data, schema, clean, t, layer)).collect())
    })
}

/// The clause of one layer: its primary match, the secondary Admin matches, and the filters of the request.
fn clause(data: &Data, schema: &Schema, clean: &Map<String, Value>, t: &Map<String, Value>, layer: &str) -> Option<Box<dyn Query>> {
    let get = |k: &str| t.get(k).and_then(Value::as_str);
    let phrase = |field: &str, analyzer, v: &str, slop| q::phrase(schema, field, analyzer, v, slop, 1.0);
    let mut must: Vec<Option<Box<dyn Query>>> = Vec::new();
    let mut should: Vec<Box<dyn Query>> = Vec::new();
    // The first Admin input that the clause adds as a secondary match (`addSec*`).
    let from = match layer {
        "venue" => {
            must.push(phrase("phrase_default", Analyzer::Query, get("query")?, 0));
            0
        }
        "address" => {
            must.push(phrase("address_number", Analyzer::Housenumber, get("housenumber")?, 0));
            must.push(phrase("address_street", Analyzer::Query, get("street")?, 4));
            if let Some(unit) = get("unit") {
                must.push(phrase("address_unit", Analyzer::Unit, unit, 0));
            }
            should.extend(phrase("phrase_default", Analyzer::Query, get("housenumber")?, 0));
            0
        }
        "housenumber" if get("street").is_none() => {
            must.push(phrase("address_number", Analyzer::Housenumber, get("housenumber")?, 0));
            0
        }
        "street" => {
            must.push(phrase("address_street", Analyzer::Query, get("street")?, 4));
            0
        }
        "postalcode" | "postalcode_structured" => {
            let z = get("postalcode")?;
            let mut any: Vec<_> = phrase("parent_postalcode", Analyzer::Admin, z, 0).into_iter().collect();
            if layer == "postalcode_structured" {
                any.extend(phrase("address_zip", Analyzer::Zip, z, 0));
            }
            must.push(q::any(any));
            2
        }
        "locality_as_borough" => {
            must.push(admin(data, schema, get("city")?, &["borough"]));
            3
        }
        _ => {
            let i = SECONDARY.iter().position(|(_, pts)| pts.contains(&layer))?;
            must.push(admin(data, schema, get(SECONDARY[i].0)?, &[layer]));
            i + 1
        }
    };
    if matches!(layer, "address" | "street" | "housenumber")
        && let Some(z) = get("postalcode")
    {
        should.extend(phrase("address_zip", Analyzer::Zip, z, 0));
    }
    for (k, pts) in &SECONDARY[from..] {
        if let Some(v) = get(k) {
            must.push(admin(data, schema, v, pts));
        }
    }
    let mut filters = search::filters(data, schema, clean);
    let layer = match layer {
        "housenumber" => "address",
        "postalcode_structured" => "postalcode",
        "locality_as_borough" => "borough",
        l => l,
    };
    filters.push(q::terms(schema, "layer", &[layer.to_owned()])?);
    search::query(must, should, filters)
}

/// A phrase on `parent_<placetype>` for one of `pts`, or `parent_<placetype>_a` (`addSecondary` and `addPrimary`).
/// The index has no `_a` field: the ids of the Admin areas with this abbreviation replace it.
fn admin(data: &Data, schema: &Schema, value: &str, pts: &[&str]) -> Option<Box<dyn Query>> {
    let mut any: Vec<Box<dyn Query>> = pts.iter().filter_map(|pt| q::phrase(schema, &format!("parent_{pt}"), Analyzer::Admin, value, 0, 1.0)).collect();
    for a in data.admin.areas() {
        if pts.contains(&a.placetype.as_str()) && a.abbr.as_ref().is_some_and(|x| x.eq_ignore_ascii_case(value.trim())) {
            any.extend(q::terms(schema, &format!("parent_{}_id", a.placetype), &[a.id.to_string()]));
        }
    }
    q::any(any)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn query_types() {
        let t = |v: Value| v.as_object().unwrap().clone();
        use serde_json::Value;
        assert!(super::applies(&t(json!({"street": "rue de la loi", "housenumber": "16"}))));
        assert!(super::applies(&t(json!({"postalcode": "1000", "city": "bruxelles"}))));
        assert!(!super::applies(&t(json!({"query": "atomium"}))));
        assert!(!super::applies(&t(json!({"city": "gent"}))));
        assert!(super::admin_only(&t(json!({"city": "gent"}))));
        assert!(!super::admin_only(&t(json!({"query": "atomium", "city": "gent"}))));
    }
}
