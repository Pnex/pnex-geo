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
pub mod fallback;
pub mod sanitize;
pub mod search;
pub mod targets;

/// One Index per Partition, and the data of `changeLanguage`.
pub struct Data {
    pub partitions: Vec<(IndexReader, Schema)>,
    pub translations: Translations,
    pub types: TypeMapping,
    /// The Admin areas of the coarse reverse (`pelias/pip-service`).
    pub admin: admin::AdminIndex,
    /// The names of the Admin areas in all the languages, after `peliasQuery`, to their placetype and WOF id.
    pub admin_names: HashMap<String, Vec<(String, i64)>>,
}

impl Data {
    pub fn open(dirs: &[impl AsRef<std::path::Path>], translations: Translations, admin: admin::AdminIndex) -> index::tantivy::Result<Data> {
        let mut partitions = Vec::new();
        for dir in dirs {
            let i = Index::open_in_dir(dir)?;
            index::register(&i);
            partitions.push((i.reader()?, i.schema()));
        }
        let searchers: Vec<_> = partitions.iter().map(|(r, s): &(IndexReader, Schema)| (r.searcher(), s.clone())).collect();
        let types = TypeMapping::discover(&searchers)?;
        let mut admin_names: HashMap<String, Vec<(String, i64)>> = HashMap::new();
        for a in admin.areas() {
            let names = std::iter::once(&a.name).chain(translations.get(&a.id).into_iter().flat_map(|t| t.values()));
            for n in names {
                let v = admin_names.entry(search::key(n)).or_default();
                if !v.iter().any(|x| x.1 == a.id) {
                    v.push((a.placetype.clone(), a.id));
                }
            }
        }
        Ok(Data { partitions, translations, types, admin, admin_names })
    }
}

/// The OpenAPI 3.1 document of the routes below (`docs/architecture/ui.md`).
pub const OPENAPI: &str = include_str!("openapi.json");

/// The routes, as `OPENAPI` lists them. The test `openapi_lists_the_routes` keeps the two in step.
pub const ROUTES: [&str; 13] = [
    "/v1/place",
    "/v1/reverse",
    "/health/live",
    "/v1/openapi.json",
    "/v1/autocomplete",
    "/v1/search",
    "/v1/search/structured",
    "/v1/nearby",
    "/status",
    "/v1/attribution",
    "/v1",
    "/health/ready",
    "/metrics",
];

/// `public/attribution.md` of `pelias/api` as HTML, for `/v1/attribution` and `/v1`.
/// shortcut: one fixed list of sources; build it from the Artifact manifest when the manifest exists.
const ATTRIBUTION: &str = include_str!("attribution.html");

pub fn router(data: Data) -> Router {
    // The model loads in a background thread (about 7 s); `/v1/search` uses `search::parse` until it is ready.
        if let Ok(dir) = std::env::var("LIBPOSTAL_DATA") {
        std::thread::spawn(move || {
            if let Err(e) = postal::setup(&dir) {
                eprintln!("{e}");
            }
        });
    }
    Router::new()
        .route(ROUTES[0], get(place))
        .route(ROUTES[1], get(reverse))
        .route(ROUTES[2], get(|| async { "ok" }))
        .route(ROUTES[3], get(|| async { ([(header::CONTENT_TYPE, "application/json")], OPENAPI) }))
        .route(ROUTES[4], get(autocomplete))
        // Pelias reads the parameters of `POST /v1/search` from the query string too.
        .route(ROUTES[5], get(search_route).post(search_route))
        .route(ROUTES[6], get(structured))
        .route(ROUTES[7], get(nearby))
        .route(ROUTES[8], get(|| async { "status: ok" }))
        .route(ROUTES[9], get(|| async { axum::response::Html(ATTRIBUTION) }))
        .route(ROUTES[10], get(|| async { axum::response::Html(ATTRIBUTION) }))
        .route(ROUTES[11], get(ready))
        .route(ROUTES[12], get(metrics))
        .layer(axum::middleware::from_fn(count))
        .layer(tower_http::catch_panic::CatchPanicLayer::new())
        .with_state(Arc::new(data))
}

/// Requests and time per route and status, for `/metrics`.
static REQUESTS: std::sync::LazyLock<std::sync::Mutex<std::collections::BTreeMap<(String, u16), (u64, f64)>>> =
    std::sync::LazyLock::new(Default::default);

async fn count(req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    let route = req.extensions().get::<axum::extract::MatchedPath>().map_or("other", |p| p.as_str()).to_owned();
    let t = std::time::Instant::now();
    let res = next.run(req).await;
    let mut m = REQUESTS.lock().expect("metrics lock");
    let e = m.entry((route, res.status().as_u16())).or_default();
    e.0 += 1;
    e.1 += t.elapsed().as_secs_f64();
    res
}

/// Prometheus text. shortcut: the request metrics only; add the Cache metrics of `storage.md` §6.4 with the Cache.
async fn metrics(State(data): State<Arc<Data>>) -> impl IntoResponse {
    use std::fmt::Write as _;
    let mut out = String::from("# TYPE geo_requests_total counter\n");
    let m = REQUESTS.lock().expect("metrics lock").clone();
    for ((route, status), (n, _)) in &m {
        let _ = writeln!(out, "geo_requests_total{{route=\"{route}\",status=\"{status}\"}} {n}");
    }
    out.push_str("# TYPE geo_request_seconds_sum counter\n");
    for ((route, status), (_, t)) in &m {
        let _ = writeln!(out, "geo_request_seconds_sum{{route=\"{route}\",status=\"{status}\"}} {t:.6}");
    }
    out.push_str("# TYPE geo_index_documents gauge\n");
    for (i, (reader, _)) in data.partitions.iter().enumerate() {
        let _ = writeln!(out, "geo_index_documents{{partition=\"{i}\"}} {}", reader.searcher().num_docs());
    }
    ([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], out)
}

/// `/health/ready`. All the Components load before the port opens, so a response means ready.
/// shortcut: no per-Component readiness yet (D39); it comes with the load of the Artifact from S3.
async fn ready(State(data): State<Arc<Data>>) -> impl IntoResponse {
    let docs: Vec<u64> = data.partitions.iter().map(|(r, _)| r.searcher().num_docs()).collect();
    let libpostal = match (postal::ready(), std::env::var_os("LIBPOSTAL_DATA")) {
        (true, _) => "ready",
        (false, Some(_)) => "loading",
        (false, None) => "absent",
    };
    Json(json!({ "status": "ready", "components": { "index": { "status": "ready", "documents": docs }, "admin": { "status": "ready", "areas": data.admin.areas().len() }, "libpostal": { "status": libpostal } } }))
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

/// The `/v1/reverse` chain of `routes/v1.js`.
async fn reverse(State(data): State<Arc<Data>>, headers: HeaderMap, Query(q): Query<Vec<(String, String)>>) -> impl IntoResponse {
    reverse_chain(&data, &headers, &q, false)
}

/// The `/v1/nearby` chain: the reverse query with `categories`, and no coarse reverse.
async fn nearby(State(data): State<Arc<Data>>, headers: HeaderMap, Query(q): Query<Vec<(String, String)>>) -> impl IntoResponse {
    reverse_chain(&data, &headers, &q, true)
}

fn reverse_chain(data: &Data, headers: &HeaderMap, q: &[(String, String)], nearby: bool) -> (StatusCode, Json<Value>) {
    let header = headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok());
    let rest: Vec<(String, String)> = q.iter().filter(|(k, _)| !(nearby && k == "categories")).cloned().collect();
    let mut s = sanitize::reverse(&rest, header, &data.types, &[]);
    if nearby {
        sanitize::categories(q.iter().find(|(k, _)| k == "categories").map(|(_, v)| v.as_str()), &mut s);
    }
    let mut warnings = s.warnings.clone();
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
        let mut hits = Vec::new();
        if !layers.is_empty() {
            for (reader, schema) in &data.partitions {
                let searcher = reader.searcher();
                let radius = f("boundary.circle.radius").unwrap_or(1.0);
                let mut filters = Vec::new();
                // `view/boundary_country.js` matches `parent.country_a`. The Admin lookup sets it from the country
                // area, so the ids of the countries with these codes give the same Places.
                if let Some(codes) = strings("boundary.country").filter(|c| !c.is_empty()) {
                    let ids: Vec<String> = data
                        .admin
                        .areas()
                        .iter()
                        .filter(|a| a.placetype == "country" && a.abbr.as_ref().is_some_and(|x| codes.iter().any(|c| c.eq_ignore_ascii_case(x))))
                        .map(|a| a.id.to_string())
                        .collect();
                    filters.push(index::reverse::parent_country(schema, &ids));
                }
                if let Some(gid) = s.clean.get("boundary.gid").and_then(Value::as_str) {
                    filters.push(index::reverse::parent_id(schema, gid));
                }
                let categories = search::strings(&s.clean, "categories");
                if !categories.is_empty() {
                    filters.push(index::search::terms(schema, "category", &categories).unwrap_or_else(|| Box::new(index::tantivy::query::EmptyQuery)));
                }
                for (d, a) in index::reverse::nearby(&searcher, schema, lat, lon, radius, &layers, &sources, &filters, query_size).unwrap_or_default() {
                    if let Ok(p) = index::place::stored(&searcher, schema, a) {
                        hits.push((d, p));
                    }
                }
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        hits.truncate(query_size);
        let mut places: Vec<Value> = hits.into_iter().map(|h| h.1).collect();
        // `coarseReverseShouldExecute`: no Place, and not only non-coarse layers.
        let asked = strings("layers").unwrap_or_default();
        let only_non_coarse = !asked.is_empty() && asked.iter().all(|l| NON_COARSE.contains(&l.as_str()));
        if places.is_empty() && !only_non_coarse && !nearby {
            if s.clean.contains_key("boundary.circle.radius") {
                warnings.push("boundary.circle.radius is not applicable for coarse reverse".into());
            }
            places.extend(coarse_reverse(&data.admin, lat, lon, &asked));
        }
        let lang = lang_of(&s.clean);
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
    envelope(headers, s.clean, warnings, s.errors, features)
}

/// The request language that the sanitizers put in `clean.lang`.
pub(crate) fn lang_of(clean: &Map<String, Value>) -> index::place::Lang {
    let l = |k: &str| clean.get("lang").and_then(|v| v[k].as_str()).unwrap_or("").to_owned();
    index::place::Lang { name: l("name"), iso6391: l("iso6391"), iso6393: l("iso6393"), via: l("via") }
}

/// The `/v1/autocomplete` chain of `routes/v1.js`, with the query of `query/autocomplete.js`, simplified:
/// the complete words must be a phrase of the name, and the last word must match the start of a word of the
/// name (edge n-gram) or of an Admin area, with a constant score, and `focus_point_distance_filter`. No Parser yet.
async fn autocomplete(State(data): State<Arc<Data>>, headers: HeaderMap, Query(q): Query<Vec<(String, String)>>) -> impl IntoResponse {
    let header = headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok());
    let s = sanitize::search(&q, header, &data.types, &[]);
    let mut features = Vec::new();
    if s.errors.is_empty() {
        let text = s.clean.get("text").and_then(Value::as_str).unwrap_or("");
        let (complete, last) = search::split_tokens(text);
        let mut geo = search::geo(&s.clean, 15.0, 3.0, 50.0);
        // `focus_point_distance_filter`: a short text finds an address or a street only near the focus point.
        const KM: [f64; 8] = [100.0, 200.0, 400.0, 600.0, 900.0, 1200.0, 1600.0, 2000.0];
        let chars = text.chars().count();
        if (1..=8).contains(&chars) {
            geo.near_focus_km = Some(KM[chars - 1]);
        }
        let places = search::places(&data, &s.clean, &geo, |schema| {
            // `phrase_first_tokens_only`: the complete words are a phrase of the name.
            // With a house number and a street (the Parser of Pelias), the address fields in place of the name.
            let mut scoring = Vec::new();
            let head = search::parse(&complete.join(" "));
            if let (Some(street), Some(number)) = (&head.street, &head.housenumber) {
                scoring.push(index::search::match_all(schema, "address_street", analysis::Analyzer::Query, street, 1.0));
                scoring.push(index::search::match_all(schema, "address_number", analysis::Analyzer::Housenumber, number, 2.0));
            } else if !complete.is_empty() {
                scoring.push(index::search::phrase(schema, "phrase_default", analysis::Analyzer::Query, &complete.join(" "), 3, 1.0));
            }
            if let Some(last) = &last {
                let mut any = vec![index::search::match_all(schema, "name_default", analysis::Analyzer::Query, last, 100.0)?];
                for pt in index::PLACETYPES {
                    any.extend(index::search::match_all(schema, &format!("parent_{pt}_ngram"), analysis::Analyzer::Admin, last, 1.0));
                }
                // `ngrams_last_token_only_multi`: a filter in `constant_score`, so the match adds 1.
                scoring.push(index::search::any(any).map(|q| Box::new(index::tantivy::query::ConstScoreQuery::new(q, 1.0)) as Box<dyn index::tantivy::query::Query>));
            }
            search::query(scoring, Vec::new(), search::filters(&data, schema, &s.clean))
        });
        let places: Vec<Value> = places.into_iter().map(|p| p.1).collect();
        features = search::features(&data, &s.clean, &places, |_, _| {});
    }
    envelope(&headers, s.clean, s.warnings, s.errors, features)
}

/// The `/v1/search` chain of `routes/v1.js`: libpostal, Placeholder (simplified), `address_search_using_ids`, the
/// Fallback query, then `text_query` with the rules of `search::parse` in place of the Parser.
async fn search_route(State(data): State<Arc<Data>>, headers: HeaderMap, Query(q): Query<Vec<(String, String)>>) -> impl IntoResponse {
    let header = headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok());
    let mut s = sanitize::search(&q, header, &data.types, &[]);
    let mut features = Vec::new();
    if s.errors.is_empty() {
        let text = s.clean.get("text").and_then(Value::as_str).unwrap_or("").to_owned();
        // `libpostalShouldExecute`: libpostal first, except for a request on WOF only; then the rules of `search::parse`.
        let wof_only = search::strings(&s.clean, "sources") == ["whosonfirst"];
        let libpostal_text = if wof_only { None } else { search::libpostal(&text) };
        let geo = search::geo(&s.clean, 3.0, 2.0, 50.0);
        // With a libpostal parse: Placeholder for Admin areas only, else `address_search_using_ids`, then the Fallback query.
        // Without results, the Parser (`shouldDeferToPeliasParser`): here `text_query` with the rules of `search::parse`.
        let hits = match &libpostal_text {
            Some(t) if fallback::admin_only(t) => Some(fallback::admin_places(&data, &s.clean, t, &geo)),
            Some(t) if fallback::applies(t) => {
                fallback::with_ids_applies(t).then(|| fallback::with_ids(&data, &s.clean, t, &geo)).flatten().or_else(|| fallback::places(&data, &s.clean, t, &geo))
            }
            _ => None,
        }
        .filter(|h| !h.is_empty());
        let (hits, parsed_text) = match hits {
            Some(h) => (h, libpostal_text.unwrap_or_default()),
            None => {
                let p = search::parse(&text);
                let t = p.json();
                (search::places(&data, &s.clean, &geo, |schema| text_query(&data, schema, &s.clean, &p)), t)
            }
        };
        let places: Vec<Value> = hits.into_iter().map(|h| h.1).collect();
        features = search::features(&data, &s.clean, &places, |_, f| {
            let c = search::fallback_confidence(Some(&parsed_text), f["properties"]["layer"].as_str().unwrap_or(""));
            f["properties"]["confidence"] = index::place::js_numbers(&json!(c));
        });
        s.clean.insert("parsed_text".into(), Value::Object(parsed_text));
    }
    envelope(&headers, s.clean, s.warnings, s.errors, features)
}

/// `_synthesize_analysis.js`: the structured parameters and their name in `parsed_text`, from the most specific.
const STRUCTURED: [(&str, &str); 9] = [
    ("venue", "query"),
    ("address", "address"),
    ("neighbourhood", "neighbourhood"),
    ("borough", "borough"),
    ("locality", "city"),
    ("county", "county"),
    ("region", "state"),
    ("postalcode", "postalcode"),
    ("country", "country"),
];

/// The placetypes that each structured Admin parameter matches.
fn structured_placetypes(param: &str) -> &'static [&'static str] {
    match param {
        "neighbourhood" => &["neighbourhood", "macrohood"],
        "borough" => &["borough"],
        "locality" => &["locality", "localadmin"],
        "county" => &["county", "macrocounty"],
        "region" => &["region", "macroregion"],
        "country" => &["country", "dependency"],
        _ => &[],
    }
}

/// The `/v1/search/structured` chain, simplified as `/v1/search`. The search sanitizers check the common
/// parameters, with the structured parameters joined as `text`.
async fn structured(State(data): State<Arc<Data>>, headers: HeaderMap, Query(q): Query<Vec<(String, String)>>) -> impl IntoResponse {
    let header = headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok());
    let mut parsed_text = Map::new();
    let mut fields: Vec<(&str, String)> = Vec::new();
    for (param, name) in STRUCTURED {
        if let Some((_, v)) = q.iter().find(|(k, v)| k == param && !v.trim().is_empty()) {
            let v = v.split_whitespace().collect::<Vec<_>>().join(" ");
            parsed_text.insert(name.into(), json!(v));
            fields.push((param, v));
        }
    }
    let mut rest: Vec<(String, String)> = q.iter().filter(|(k, _)| !STRUCTURED.iter().any(|(p, _)| p == k)).cloned().collect();
    rest.push(("text".into(), fields.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join(", ")));
    let mut s = sanitize::search(&rest, header, &data.types, &[]);
    s.clean.remove("text");
    if fields.is_empty() {
        s.errors.retain(|e| !e.contains("'text'"));
        let names: Vec<&str> = STRUCTURED.iter().map(|f| f.0).collect();
        s.errors.push(format!("at least one of the following fields is required: {}", names.join(", ")));
    } else {
        s.clean.insert("parsed_text".into(), Value::Object(parsed_text));
    }
    let mut features = Vec::new();
    if s.errors.is_empty() {
        let get = |k: &str| fields.iter().find(|f| f.0 == k).map(|f| f.1.clone());
        let mut parsed = match (get("venue"), get("address")) {
            (_, Some(a)) => search::parse(&a),
            (Some(v), None) => search::parse(&v.replace(',', " ")),
            (None, None) => search::Parsed::default(),
        };
        parsed.postcode = get("postalcode");
        // `structured_libpostal`: the house number and the street of `address` go to `parsed_text`.
        if let (Some(h), Some(st), Some(Value::Object(t))) = (&parsed.housenumber, &parsed.street, s.clean.get_mut("parsed_text")) {
            t.insert("housenumber".into(), json!(h));
            t.insert("street".into(), json!(st));
        }
        let geo = search::geo(&s.clean, 3.0, 2.0, 50.0);
        // With no venue and no address, the result is the most specific Admin area (`trimByGranularityStructured`).
        let layers: Vec<String> = if parsed.name.is_empty() {
            fields.iter().find_map(|f| Some(structured_placetypes(f.0)).filter(|l| !l.is_empty())).unwrap_or(&[]).iter().map(|l| l.to_string()).collect()
        } else {
            Vec::new()
        };
        let hits = search::places(&data, &s.clean, &geo, |schema| {
            use analysis::Analyzer;
            use index::search as iq;
            let mut scoring = Vec::new();
            let mut admin_should = Vec::new();
            let mut filters = search::filters(&data, schema, &s.clean);
            if !parsed.name.is_empty() {
                let Some(q) = text_query(&data, schema, &Map::new(), &parsed) else { return None };
                scoring.push(Some(q));
            }
            for (param, value) in &fields {
                let pts = structured_placetypes(param);
                if pts.is_empty() {
                    continue;
                }
                let code = *param == "country" && (2..=3).contains(&value.len());
                let ids: Vec<String> = data
                    .admin
                    .areas()
                    .iter()
                    .filter(|a| code && a.placetype == "country" && a.abbr.as_ref().is_some_and(|x| x.eq_ignore_ascii_case(value)))
                    .map(|a| a.id.to_string())
                    .collect();
                if !ids.is_empty() {
                    filters.push(index::reverse::parent_country(schema, &ids));
                    continue;
                }
                let mut any: Vec<_> = pts.iter().filter_map(|pt| iq::phrase(schema, &format!("parent_{pt}"), Analyzer::Admin, value, 0, 1.0)).collect();
                any.extend(search::admin_ids(&data, schema, value, 5.0));
                if parsed.name.is_empty() && pts.iter().any(|pt| layers.iter().any(|l| l == pt)) {
                    // The Admin area itself: its name.
                    any.extend(iq::phrase(schema, "phrase_default", Analyzer::Query, value, 0, 1.0));
                }
                // With an address or a venue, the Admin areas add to the score (see `text_query`).
                if parsed.name.is_empty() {
                    scoring.push(iq::any(any));
                } else {
                    admin_should.extend(iq::any(any));
                }
            }
            if !layers.is_empty() {
                filters.push(iq::terms(schema, "layer", &layers)?);
            }
            let mut should = admin_should;
            should.extend(
                parsed
                    .postcode
                    .iter()
                    .flat_map(|z| [iq::match_all(schema, "address_zip", Analyzer::Zip, z, 2000.0), iq::match_all(schema, "parent_postalcode", Analyzer::Admin, z, 1.0)])
                    .flatten(),
            );
            if scoring.is_empty() {
                // Only a postcode or a country code: the filters and the optional clauses.
                scoring.push(Some(Box::new(index::tantivy::query::AllQuery)));
            }
            search::query(scoring, should, filters)
        });
        let places: Vec<Value> = hits.into_iter().map(|h| h.1).collect();
        let parsed_text = s.clean.get("parsed_text").and_then(Value::as_object).cloned();
        features = search::features(&data, &s.clean, &places, |_, f| {
            let c = search::fallback_confidence(parsed_text.as_ref(), f["properties"]["layer"].as_str().unwrap_or(""));
            f["properties"]["confidence"] = index::place::js_numbers(&json!(c));
        });
    }
    envelope(&headers, s.clean, s.warnings, s.errors, features)
}

/// The query of a parsed text: the address (street, then house number) or the name, then the Admin words.
fn text_query(data: &Data, schema: &Schema, clean: &Map<String, Value>, p: &search::Parsed) -> Option<Box<dyn index::tantivy::query::Query>> {
    use analysis::Analyzer;
    use index::search as q;
    let mut scoring = Vec::new();
    match (&p.street, &p.housenumber) {
        (Some(street), Some(number)) => {
            // An address, or a venue with this name (`12 Monkeys`).
            let address = search::query(
                vec![q::match_all(schema, "address_street", Analyzer::Query, street, 1.0), q::match_all(schema, "address_number", Analyzer::Housenumber, number, 2.0)],
                Vec::new(),
                Vec::new(),
            );
            scoring.push(q::any(address.into_iter().chain(q::phrase(schema, "phrase_default", Analyzer::Query, &p.name, 3, 1.0)).collect()));
        }
        _ => scoring.push(q::phrase(schema, "phrase_default", Analyzer::Query, &p.name, 3, 1.0)),
    }
    // The Admin words add to the score. shortcut: optional, because the Hierarchy keeps one name per Admin area
    // ("Brussels" and not "Bruxelles"); make them required when the Hierarchy has the names per language.
    let mut should: Vec<_> = p
        .admin
        .iter()
        .filter_map(|w| q::any(index::PLACETYPES.iter().filter_map(|pt| q::match_all(schema, &format!("parent_{pt}"), Analyzer::Admin, w, 1.0)).collect()))
        .collect();
    should.extend(search::admin_ids(data, schema, &p.admin.join(" "), 5.0));
    should.extend(
        p.postcode
            .iter()
            .flat_map(|z| [q::match_all(schema, "address_zip", Analyzer::Zip, z, 2000.0), q::match_all(schema, "parent_postalcode", Analyzer::Admin, z, 1.0)])
            .flatten(),
    );
    search::query(scoring, should, search::filters(data, schema, clean))
}

/// `controller/coarse_reverse.js` with the lookup of `pelias/pip-service`: one WOF Place for the most granular
/// asked layer that contains the point.
fn coarse_reverse(admin: &admin::AdminIndex, lat: f64, lon: f64, asked: &[String]) -> Option<Value> {
    const GRANULARITIES: [&str; 14] = [
        "neighbourhood", "borough", "locality", "localadmin", "county", "macrocounty", "region", "macroregion", "dependency",
        "country", "empire", "continent", "ocean", "marinearea",
    ];
    let coarse: Vec<&str> = asked.iter().map(String::as_str).filter(|l| !matches!(*l, "venue" | "address" | "street")).collect();
    let effective: Vec<&str> = if coarse.is_empty() { GRANULARITIES.to_vec() } else { coarse };
    // The PIP service searches the asked layers, or all its layers when the request has none.
    let search: Vec<&str> = if asked.is_empty() { admin::LAYERS.to_vec() } else { asked.iter().map(String::as_str).collect() };
    // `_.dropWhile`: the first asked granularity and the coarser ones.
    let start = GRANULARITIES.iter().position(|g| effective.contains(g))?;
    let applicable = &GRANULARITIES[start..];
    let mut results: Vec<&admin::AdminArea> = Vec::new();
    for area in admin.lookup(lon, lat, &search) {
        // `localPipResolver`: the first area per placetype is `results[layer][0]`.
        if applicable.contains(&area.placetype.as_str()) && !results.iter().any(|r| r.placetype == area.placetype) {
            results.push(area);
        }
    }
    if !results.iter().any(|r| effective.contains(&r.placetype.as_str())) {
        return None;
    }
    let most = GRANULARITIES.iter().find_map(|g| results.iter().find(|r| r.placetype == *g))?;
    let parent: Map<String, Value> =
        results.iter().map(|r| (r.placetype.clone(), json!([{ "id": r.id.to_string(), "name": r.name, "abbr": r.abbr }]))).collect();
    let bbox = most.bbox.as_ref().map(|b| b.split(',').map(sanitize::parse_float).collect::<Vec<_>>());
    Some(json!({
        "gid": format!("whosonfirst:{}:{}", most.placetype, most.id),
        "name": { "default": [most.name] },
        "center": [most.centroid.1, most.centroid.0],
        "bbox": bbox,
        "parent": parent,
    }))
}

/// `geolib` 3.3.14 `getDistance`, in meters, rounded to 1 m.
pub(crate) fn geolib_distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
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
    fn openapi_lists_the_routes() {
        let spec: Value = serde_json::from_str(OPENAPI).unwrap();
        let mut paths: Vec<&str> = spec["paths"].as_object().unwrap().keys().map(String::as_str).collect();
        let mut routes = ROUTES.to_vec();
        paths.sort();
        routes.sort();
        assert_eq!(paths, routes);
    }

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
