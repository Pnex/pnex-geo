//! The Pelias-compatible HTTP routes (`docs/architecture/run.md` §6.1).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use index::place::Translations;
use index::tantivy::schema::Schema;
use index::tantivy::{Index, IndexReader};
use serde_json::{Map, Value, json};
use targets::TypeMapping;

pub mod dedupe;
pub mod sanitize;
pub mod targets;

/// One Index per Partition, and the data of `changeLanguage`.
pub struct Data {
    pub partitions: Vec<(IndexReader, Schema)>,
    pub translations: Translations,
    pub types: TypeMapping,
}

impl Data {
    pub fn open(dirs: &[impl AsRef<std::path::Path>], translations: Translations) -> index::tantivy::Result<Data> {
        let mut partitions = Vec::new();
        for dir in dirs {
            let i = Index::open_in_dir(dir)?;
            index::register(&i);
            partitions.push((i.reader()?, i.schema()));
        }
        let searchers: Vec<_> = partitions.iter().map(|(r, s): &(IndexReader, Schema)| (r.searcher(), s.clone())).collect();
        let types = TypeMapping::discover(&searchers)?;
        Ok(Data { partitions, translations, types })
    }
}

pub fn router(data: Data) -> Router {
    Router::new()
        .route("/v1/place", get(place))
        .route("/v1/reverse", get(reverse))
        .route("/health/live", get(|| async { "ok" }))
        .with_state(Arc::new(data))
}

/// `sanitizer/_ids.js`: the clean ids, or the errors.
fn sanitize_ids(raw: Option<&str>, types: &TypeMapping, errors: &mut Vec<String>) -> Option<Vec<(String, String, String)>> {
    const LENGTH: &str = "invalid param 'ids': length must be >0";
    let Some(raw) = raw.filter(|s| !s.is_empty()) else {
        errors.push(LENGTH.into());
        return None;
    };
    let mut ids: Vec<&str> = Vec::new();
    for id in raw.split(',') {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.iter().any(|s| s.is_empty()) {
        errors.push(LENGTH.into());
    }
    let format = |id: &str| format!("id `{id} is invalid: must be of the format source:layer:id for ex: 'geonames:venue:4163334'");
    let mut clean = Vec::new();
    for raw_id in ids {
        let parts: Vec<&str> = raw_id.split(':').collect();
        if parts.len() < 3 {
            errors.push(format(raw_id));
            continue;
        }
        let (source, layer, id) = (parts[0].to_lowercase(), parts[1].to_lowercase(), parts[2..].join(":"));
        if source.is_empty() || layer.is_empty() || id.is_empty() {
            errors.push(format(raw_id));
            continue;
        }
        let Some(full) = TypeMapping::get(&types.source_mapping, &source).and_then(|v| v.first()) else {
            let list = TypeMapping::keys(&types.source_mapping).join(", ");
            errors.push(format!("{source} is invalid. It must be one of these values - [{list}]"));
            continue;
        };
        if !types.layers.contains(&layer) {
            errors.push(format!("{layer} is invalid. It must be one of these values - [{}]", types.layers.join(", ")));
            continue;
        }
        clean.push((full.to_string(), layer, id));
    }
    // Pelias sets `clean.ids` only when all the ids are valid.
    (errors.is_empty()).then_some(clean)
}

async fn place(State(data): State<Arc<Data>>, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> impl IntoResponse {
    let mut errors = Vec::new();
    let ids = sanitize_ids(q.get("ids").map(String::as_str), &data.types, &mut errors);
    let mut warnings = Vec::new();
    for k in q.keys().filter(|k| !matches!(k.as_str(), "ids" | "debug" | "private" | "categories" | "lang")) {
        warnings.push(format!("Invalid Parameter: {k}"));
    }
    let header = headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok());
    let lang = sanitize::request_language(q.get("lang").map(String::as_str), header, &mut warnings);
    let mut features = Vec::new();
    for (source, layer, id) in ids.iter().flatten() {
        let gid = format!("{source}:{layer}:{id}");
        for (reader, schema) in &data.partitions {
            if let Ok(Some(mut p)) = index::place::lookup(&reader.searcher(), schema, &gid) {
                index::place::change_language(&mut p, &data.translations, &lang);
                features.push(index::place::feature(&p));
                break;
            }
        }
    }
    let mut query = Map::new();
    if let Some(ids) = &ids {
        query.insert("ids".into(), ids.iter().map(|(s, l, i)| json!({ "source": s, "layer": l, "id": i })).collect());
    }
    query.insert("private".into(), json!(false));
    query.insert("lang".into(), sanitize::lang_json(&lang));
    envelope(&headers, query, warnings, errors, features)
}

/// `geocodeJSON` and `sendJSON`: the response around the Features.
fn envelope(headers: &HeaderMap, query: Map<String, Value>, warnings: Vec<String>, errors: Vec<String>, features: Vec<Value>) -> (StatusCode, Json<Value>) {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("localhost");
    let mut geocoding = json!({ "version": "0.2", "attribution": format!("http://{host}/attribution"), "query": query });
    if !warnings.is_empty() {
        geocoding["warnings"] = json!(warnings);
    }
    if !errors.is_empty() {
        // `_.uniq` keeps every error: they are `Error` objects, unique by reference.
        geocoding["errors"] = json!(&errors);
    }
    geocoding["engine"] = json!({ "name": "Pelias", "author": "Mapzen", "version": "1.0" });
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    geocoding["timestamp"] = json!(now);
    let status = if !errors.is_empty() { StatusCode::BAD_REQUEST } else { StatusCode::OK };
    let mut body = json!({ "geocoding": geocoding, "type": "FeatureCollection", "features": features });
    if let Some(b) = extent(&features) {
        body["bbox"] = b;
    }
    (status, Json(body))
}

/// The `/v1/reverse` chain of `routes/v1.js`, without the coarse reverse.
async fn reverse(State(data): State<Arc<Data>>, headers: HeaderMap, Query(q): Query<Vec<(String, String)>>) -> impl IntoResponse {
    let header = headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok());
    let s = sanitize::reverse(&q, header, &data.types, &[]);
    let mut features = Vec::new();
    if s.errors.is_empty() {
        let f = |k: &str| s.clean.get(k).and_then(Value::as_f64);
        let (lat, lon) = (f("point.lat").unwrap_or(0.0), f("point.lon").unwrap_or(0.0));
        let strings = |k: &str| s.clean.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>());
        const NON_COARSE: [&str; 3] = ["address", "street", "venue"];
        // `query/reverse.js`: the asked layers that are not coarse, else `venue`, `address` and `street`.
        let layers = match strings("layers") {
            Some(l) if !l.is_empty() => l.into_iter().filter(|l| NON_COARSE.contains(&l.as_str())).collect(),
            _ => vec!["venue".into(), "address".into(), "street".into()],
        };
        let sources = strings("sources").unwrap_or_default();
        let size = s.clean.get("size").and_then(Value::as_u64).unwrap_or(10) as usize;
        let query_size = s.clean.get("querySize").and_then(Value::as_u64).unwrap_or(20) as usize;
        // shortcut: no coarse reverse (`controllers.coarse_reverse`) and no `boundary.country`, `boundary.gid` filters; port them next.
        let mut hits = Vec::new();
        if !layers.is_empty() {
            for (reader, schema) in &data.partitions {
                let searcher = reader.searcher();
                let radius = f("boundary.circle.radius").unwrap_or(1.0);
                for (d, a) in index::reverse::nearby(&searcher, schema, lat, lon, radius, &layers, &sources, query_size).unwrap_or_default() {
                    if let Ok(p) = index::place::stored(&searcher, schema, a) {
                        hits.push((d, p));
                    }
                }
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        hits.truncate(query_size);
        let places: Vec<Value> = hits.into_iter().map(|h| h.1).collect();
        let lang = index::place::Lang {
            name: s.clean["lang"]["name"].as_str().unwrap_or("").into(),
            iso6391: s.clean["lang"]["iso6391"].as_str().unwrap_or("").into(),
            iso6393: s.clean["lang"]["iso6393"].as_str().unwrap_or("").into(),
            via: s.clean["lang"]["via"].as_str().unwrap_or("").into(),
        };
        for i in dedupe::dedupe(&places, Some(&lang.iso6393), size) {
            let mut p = places[i].clone();
            let distance = geolib_distance(lat, lon, p["center"][1].as_f64().unwrap_or(0.0), p["center"][0].as_f64().unwrap_or(0.0)) / 1000.0;
            index::place::change_language(&mut p, &data.translations, &lang);
            let mut feature = index::place::feature(&p);
            feature["properties"]["distance"] = index::place::js_numbers(&json!(distance));
            feature["properties"]["confidence"] = index::place::js_numbers(&json!(confidence(distance)));
            features.push(feature);
        }
    }
    envelope(&headers, s.clean, s.warnings, s.errors, features)
}

/// `geolib` 3.3.14 `getDistance`, in meters, rounded to 1 m.
fn geolib_distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (a, b) = (lat1.to_radians(), lat2.to_radians());
    let cos = b.sin() * a.sin() + b.cos() * a.cos() * (lon1 - lon2).to_radians().cos();
    (cos.clamp(-1.0, 1.0).acos() * 6_378_137.0).round()
}

/// `middleware/confidenceScoreReverse.js`, from the distance in km.
fn confidence(km: f64) -> f64 {
    match km * 1000.0 {
        m if !m.is_finite() || m < 0.0 => 0.0,
        m if m < 1.0 => 1.0,
        m if m < 10.0 => 0.9,
        m if m < 100.0 => 0.8,
        m if m < 250.0 => 0.7,
        m if m < 1000.0 => 0.6,
        _ => 0.5,
    }
}

/// The bbox of all the Features: their bbox, or their point (`geojsonify.js` `computeBBox`).
fn extent(features: &[Value]) -> Option<Value> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for f in features {
        let pts: Vec<f64> = match f["bbox"].as_array() {
            Some(a) => a.iter().filter_map(Value::as_f64).collect(),
            None => f["geometry"]["coordinates"].as_array()?.iter().chain(f["geometry"]["coordinates"].as_array()?).filter_map(Value::as_f64).collect(),
        };
        let [w, s, e, n] = pts[..] else { continue };
        b = [b[0].min(w), b[1].min(s), b[2].max(e), b[3].max(n)];
    }
    (b[0] <= b[2]).then(|| index::place::js_numbers(&json!(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_errors_as_pelias() {
        let counts = [(("openaddresses", "address"), 2), (("openstreetmap", "venue"), 1)]
            .into_iter()
            .map(|((s, l), n)| ((s.to_owned(), l.to_owned()), n))
            .collect();
        let tm = TypeMapping::from_counts(&counts);
        let mut e = Vec::new();
        let ok = sanitize_ids(Some("OSM:venue:way/1,oa:address:be/x:1,OSM:venue:way/1"), &tm, &mut e).unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[1], ("openaddresses".into(), "address".into(), "be/x:1".into()));
        assert!(sanitize_ids(Some("a,,b"), &tm, &mut e).is_none());
        assert_eq!(e[0], "invalid param 'ids': length must be >0");
        assert_eq!(e[1], "id `a is invalid: must be of the format source:layer:id for ex: 'geonames:venue:4163334'");
    }
}
