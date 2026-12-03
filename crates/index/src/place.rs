//! `/v1/place`: look up Places by gid and build the Pelias GeoJSON Feature
//! (`pelias/api` `helper/geojsonify.js` and the `place` middleware chain, MIT).

use serde_json::{Map, Value, json};
use tantivy::collector::TopDocs;
use tantivy::query::TermQuery;
use tantivy::schema::{IndexRecordOption, Schema, Value as _};
use tantivy::{Searcher, TantivyDocument, Term};

/// The stored Place of `gid`, as `stored()` wrote it.
pub fn lookup(searcher: &Searcher, schema: &Schema, gid: &str) -> tantivy::Result<Option<Value>> {
    let field = |n: &str| schema.get_field(n).expect("field of the schema");
    let q = TermQuery::new(Term::from_field_text(field("gid"), gid), IndexRecordOption::Basic);
    let Some((_, address)) = searcher.search(&q, &TopDocs::with_limit(1).order_by_score())?.into_iter().next() else {
        return Ok(None);
    };
    let doc: TantivyDocument = searcher.doc(address)?;
    let bytes = doc.get_first(field("doc")).and_then(|v| v.as_bytes()).expect("stored doc");
    Ok(Some(serde_json::from_slice(bytes).expect("stored JSON")))
}

/// The countries where the label puts the house number after the street (`localNamingConventions.js`).
const FLIP: [&str; 40] = [
    "AUT", "CHE", "DEU", "SVN", "POL", "AND", "BIH", "BEL", "CZE", "DNK", "ESP", "FIN", "GRC", "HRV", "ISL", "ITA",
    "LIE", "NLD", "NOR", "PRT", "SWE", "SVK", "SMR", "VAT", "BRA", "TWN", "TUR", "ROU", "MDA", "COL", "HUN", "UKR",
    "RUS", "UZB", "TJK", "BLR", "AZE", "GEO", "KGZ", "KAZ",
];

/// `DETAILS_PROPS` order of the Admin areas. `neighbourhood` has no `_a`.
const PARENTS: [&str; 15] = [
    "postalcode", "country", "dependency", "macroregion", "region", "macrocounty", "county", "localadmin", "locality",
    "borough", "neighbourhood", "continent", "empire", "ocean", "marinearea",
];

fn first(v: &Value) -> Option<&str> {
    v.as_array()?.first()?.as_str().filter(|s| !s.is_empty())
}

/// The GeoJSON Feature of one stored Place, for a request without `lang` change.
/// shortcut: no `changeLanguage` (needs the Coarse geocoder, D32); port them next.
pub fn feature(p: &Value) -> Value {
    let gid = p["gid"].as_str().expect("gid");
    let mut parts = gid.splitn(3, ':');
    let (source, layer, id) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut props = Map::new();
    props.insert("id".into(), json!(id));
    props.insert("gid".into(), json!(gid));
    props.insert("layer".into(), json!(layer));
    props.insert("source".into(), json!(source));
    props.insert("source_id".into(), json!(id));

    let parent = &p["parent"];
    let pref = |pt: &str, key: &str| parent[pt][0][key].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let country_a = pref("country", "abbr");
    let alpha3 = country_a.clone().or_else(|| pref("dependency", "abbr"));
    if let Some(a2) = alpha3.as_deref().and_then(country_code) {
        props.insert("country_code".into(), json!(a2));
    }

    let address = &p["address"];
    let (number, street) = (first(&address["number"]), first(&address["street"]));
    if let Some(mut name) = first(&p["name"]["default"]).map(str::to_owned) {
        let flip = parent["country"].as_array().is_some_and(|c| c.iter().any(|r| r["abbr"].as_str().is_some_and(|a| FLIP.contains(&a))));
        if let (true, Some(n), Some(s)) = (flip, number, street)
            && name == format!("{n} {s}")
        {
            name = format!("{s} {n}");
        }
        props.insert("name".into(), json!(name));
    }
    // `mapFields`: the address parts, then the Admin areas. The `zip` replaces the parent `postalcode` name.
    for (key, part) in [("unit", "unit"), ("housenumber", "number"), ("street", "street")] {
        if let Some(v) = first(&address[part]) {
            props.insert(key.into(), json!(v));
        }
    }
    let postalcode = first(&address["zip"]).map(str::to_owned).or_else(|| pref("postalcode", "name"));
    if let Some(v) = &postalcode {
        props.insert("postalcode".into(), json!(v));
    }
    let has_country_gid = pref("country", "name").is_some();
    for pt in PARENTS {
        // `normalizeParentIds`: the gid exists only when the Admin area has a name.
        let name = pref(pt, "name");
        let gid = name.as_ref().and(pref(pt, "id")).map(|id| format!("{}:{pt}:{id}", pref(pt, "source").as_deref().unwrap_or("whosonfirst")));
        if pt == "postalcode" {
            if let Some(g) = gid {
                props.insert("postalcode_gid".into(), json!(g));
            }
            if !props.contains_key("accuracy") {
                let accuracy = if matches!(layer, "venue" | "address") { "point" } else { "centroid" };
                props.insert("accuracy".into(), json!(accuracy));
            }
            continue;
        }
        if pt == "empire" && has_country_gid {
            continue;
        }
        if let Some(n) = name {
            props.insert(pt.into(), json!(n));
        }
        if let Some(g) = gid {
            props.insert(format!("{pt}_gid"), json!(g));
        }
        if pt != "neighbourhood"
            && let Some(a) = pref(pt, "abbr")
        {
            props.insert(format!("{pt}_a"), json!(a));
        }
    }
    let label = label(layer, source, props.get("name").and_then(Value::as_str), parent);
    if !label.is_empty() {
        props.insert("label".into(), json!(label));
    }
    if let Some(ns) = p["addendum"].as_object().filter(|m| !m.is_empty()) {
        let decoded: Map<String, Value> =
            ns.iter().filter_map(|(k, v)| Some((k.clone(), serde_json::from_str(v.as_str()?).ok()?))).collect();
        if !decoded.is_empty() {
            props.insert("addendum".into(), Value::Object(decoded));
        }
    }
    let mut f = json!({ "type": "Feature", "geometry": { "type": "Point", "coordinates": p["center"] }, "properties": props });
    if p["bbox"].is_array() {
        f["bbox"] = p["bbox"].clone();
    }
    f
}

/// `iso3166.info(code).alpha2`, for an alpha-3 or an alpha-2 code.
fn country_code(code: &str) -> Option<&'static str> {
    let c = isocountry::CountryCode::for_alpha3_caseless(code).or_else(|_| isocountry::CountryCode::for_alpha2_caseless(code)).ok()?;
    Some(c.alpha2())
}

/// The first name of the Admin area `pt`: `None` if the Place has no `pt`. In Pelias, `pt_a` exists with `pt`.
fn admin<'a>(parent: &'a Value, pt: &str, key: &str) -> Option<Option<&'a str>> {
    let first = parent[pt].as_array()?.first()?;
    Some(first[key].as_str())
}

/// `getFirstProperty`: the first name of the first Admin area of `fields` that the Place has.
fn first_property<'a>(parent: &'a Value, fields: &[&str]) -> Option<&'a str> {
    fields.iter().find_map(|f| admin(parent, f, "name")).flatten()
}

/// `normalizeString` of `pelias/labels`.
/// shortcut: NFD and no marks instead of the `remove-accents` table, same for Latin letters; port the table if a label differs.
fn normalize(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let lower = s.to_lowercase();
    let words: Vec<&str> = lower.split([' ', ',', '-']).filter(|w| !w.is_empty()).collect();
    words.join(" ").nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect()
}

/// `getUniqueRegionalValue` of `pelias/labels`.
fn unique_regional<'a>(layer: &str, parent: &'a Value) -> Option<&'a str> {
    if admin(parent, "dependency", "name").is_some() {
        return None;
    }
    if layer == "region" {
        return admin(parent, "region", "name").flatten();
    }
    let local = first_property(parent, &["locality", "localadmin"]);
    if let Some(region) = admin(parent, "region", "name") {
        if normalize(local.unwrap_or("")) == normalize(region.unwrap_or("")) {
            return None;
        }
        // `region_a` exists when `region` exists: a null abbreviation gives no part, not the name.
        return admin(parent, "region", "abbr").flatten();
    }
    None
}

/// The `label` of `pelias/labels` (MIT) with the `default` and `FRA` schemas.
/// shortcut: the other country schemas (USA, GBR, CAN, AUS, ITA, KOR, JPN, MCO, SGP) use `default`; port them with their Build.
fn label(layer: &str, source: &str, name: Option<&str>, parent: &Value) -> String {
    let country_a = admin(parent, "country", "abbr").flatten().map(str::to_uppercase);
    let in_usa_can = matches!(country_a.as_deref(), Some("USA" | "CAN"));
    let country = admin(parent, "country", "name").flatten();
    let prefix = if (layer == "region" && matches!(source, "geonames" | "whosonfirst") && in_usa_can)
        || (layer == "country" && country.is_some_and(|c| !c.is_empty()))
    {
        None
    } else {
        name
    };
    let admin_parts: Vec<Option<&str>> = if country_a.as_deref() == Some("FRA") {
        let overseas = admin(parent, "region", "abbr").flatten().is_some_and(|a| ["GF", "GP", "MQ", "RE", "YT"].contains(&a));
        let last = if overseas { &["region", "dependency", "country"][..] } else { &["dependency", "country"][..] };
        vec![first_property(parent, &["locality", "localadmin", "county", "macrocounty"]), first_property(parent, last)]
    } else {
        vec![
            first_property(parent, &["locality", "localadmin"]),
            unique_regional(layer, parent),
            first_property(parent, &["dependency", "country"]),
        ]
    };
    let mut parts: Vec<&str> = std::iter::once(prefix).chain(admin_parts).flatten().filter(|s| !s.is_empty()).collect();
    if parts.len() > 1 && parts[0] == parts[1] {
        parts.remove(1);
    }
    parts.join(", ").trim().to_owned()
}
