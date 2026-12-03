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
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("localhost");
    let mut geocoding = json!({ "version": "0.2", "attribution": format!("http://{host}/attribution"), "query": query });
    if !warnings.is_empty() {
        geocoding["warnings"] = json!(warnings);
    }
    if !errors.is_empty() {
        // `_.uniq` keeps every error: they are `Error` objects, unique by reference.
        geocoding["errors"] = json!(errors);
    }
    geocoding["engine"] = json!({ "name": "Pelias", "author": "Mapzen", "version": "1.0" });
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    geocoding["timestamp"] = json!(now);
    let status = if geocoding.get("errors").is_some() { StatusCode::BAD_REQUEST } else { StatusCode::OK };
    let mut body = json!({ "geocoding": geocoding, "type": "FeatureCollection", "features": features });
    if let Some(b) = extent(&features) {
        body["bbox"] = b;
    }
    (status, Json(body))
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
