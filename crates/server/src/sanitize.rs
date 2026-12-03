//! The Pelias sanitizers of `/v1/search` (`pelias/api` `sanitizer/search.js`, MIT).
//! Not ported yet: `geo_search`, `boundary_country`, `categories`, `boundary_gid`, `request_language`.

use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use crate::targets::{Mapping, TypeMapping};

#[derive(Debug, Default)]
pub struct Sanitized {
    pub clean: Map<String, Value>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// The parameter groups of `search.js` that `api.defaultParameters` can fill.
const GROUPS: [&[&str]; 10] = [
    &["text"],
    &["size"],
    &["sources"],
    &["layers"],
    &["focus.point.lon", "focus.point.lat"],
    &["boundary.rect.min_lon", "boundary.rect.max_lon", "boundary.rect.min_lat", "boundary.rect.max_lat"],
    &["boundary.circle.lon", "boundary.circle.lat"],
    &["boundary.circle.radius"],
    &["boundary.country"],
    &["boundary.gid"],
];

/// The `expected()` names of the search sanitizers: any other parameter gives a warning.
const EXPECTED: [&str; 19] = [
    "debug", "text", "size", "layers", "sources", "private", "focus.point.lat", "focus.point.lon", "boundary.circle.lon",
    "boundary.circle.lat", "boundary.circle.radius", "boundary.rect.min_lat", "boundary.rect.max_lat", "boundary.rect.min_lon",
    "boundary.rect.max_lon", "boundary.country", "categories", "lang", "boundary.gid",
];

/// `sanitizer/search.js` on the query parameters, in their order. `defaults` is `api.defaultParameters`.
pub fn search(query: &[(String, String)], tm: &TypeMapping, defaults: &[(&str, &str)]) -> Sanitized {
    let mut s = Sanitized::default();
    // `qs` keeps the first position of a key; a repeated key is an array.
    let mut raw: Vec<(String, Vec<String>)> = Vec::new();
    for (k, v) in query {
        match raw.iter_mut().find(|(key, _)| key == k) {
            Some((_, vs)) => vs.push(v.clone()),
            None => raw.push((k.clone(), vec![v.clone()])),
        }
    }
    for group in GROUPS {
        if group.iter().all(|p| !raw.iter().any(|(k, _)| k == p)) && group.iter().all(|p| defaults.iter().any(|(k, _)| k == p)) {
            for p in group {
                let v = defaults.iter().find(|(k, _)| k == p).map(|(_, v)| v.to_string()).unwrap_or_default();
                raw.push((p.to_string(), vec![v]));
            }
        }
    }
    raw.retain(|(k, vs)| {
        if vs.len() > 1 {
            s.errors.push(format!("'{k}' parameter can only have one value"));
        }
        vs.len() == 1
    });
    let get = |k: &str| raw.iter().find(|(key, _)| key == k).map(|(_, v)| v[0].as_str());

    text(get("text"), &mut s);
    size(get("size"), &mut s);
    targets("layers", get("layers"), &tm.layer_mapping, &mut s);
    targets("sources", get("sources"), &tm.source_mapping, &mut s);
    address_layer_filter(tm, &mut s);
    sources_and_layers(tm, &mut s);
    s.clean.insert("private".into(), json!(get("private").is_some_and(|v| v == "true" || v == "1")));
    // shortcut: `request_language` gives the English default; read `lang` and `Accept-Language` when the route needs them.
    s.clean.insert("lang".into(), json!({ "name": "English", "iso6391": "en", "iso6393": "eng", "via": "default", "defaulted": true }));
    for (k, _) in &raw {
        if !EXPECTED.contains(&k.as_str()) {
            s.warnings.push(format!("Invalid Parameter: {k}"));
        }
    }
    // `middleware/sizeCalculator.js`.
    if let Some(n) = s.clean.get("size").and_then(Value::as_i64) {
        s.clean.insert("querySize".into(), json!(20.max(n * 2)));
    }
    for key in ["positive_layers", "negative_layers", "positive_sources", "negative_sources"] {
        s.clean.remove(key);
    }
    s
}

/// `helper/unicode.js` `normalize`.
pub fn normalize(s: &str) -> String {
    let unsupported = |c: char| {
        let u = c as u32;
        matches!(u, 0x2070..=0x2BFF | 0x02B0..=0x02FF | 0x1400..=0x167F | 0x1D100..=0x1D1FF | 0x1D400..=0x1D7FF
            | 0x1F1E6..=0x1F1FF | 0x1F300..=0x1F5FF | 0x1F600..=0x1F64F | 0x1F680..=0x1F6FF | 0x1F780..=0x1F7FF | 0x1F900..=0x1F9FF)
    };
    let mark = |c: char| {
        let u = c as u32;
        matches!(u, 0x200D | 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F | 0x3099 | 0x309A)
    };
    let space = |c: char| matches!(c as u32, 0x00A0 | 0x1680 | 0x180E | 0x2000..=0x200B | 0x202F | 0x205F | 0x3000 | 0xFEFF);
    s.nfkc()
        .filter(|c| !matches!(*c as u32, 0x00..=0x1F | 0x7F | 0x80..=0x9F))
        .map(|c| if space(c) { ' ' } else { c })
        .filter(|c| !unsupported(*c) && !mark(*c))
        .collect()
}

/// `sanitizer/_text.js`.
fn text(raw: Option<&str>, s: &mut Sanitized) {
    const QUOTES: &str = "\"'«»‘’‚‛“”„‟‹›⹂「」『』〝〞〟﹁﹂﹃﹄＂＇｢｣";
    let t = normalize(raw.unwrap_or(""));
    let t = t.trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}').trim_matches(|c| QUOTES.contains(c));
    if t.is_empty() {
        s.errors.push("invalid param 'text': text length, must be >0".into());
        return;
    }
    let mut t = t.to_owned();
    if t.encode_utf16().count() > 140 && t.graphemes(true).count() > 140 {
        s.warnings.push("param 'text' truncated to 140 characters".into());
        t = t.graphemes(true).take(140).collect();
    }
    s.clean.insert("text".into(), json!(t));
}

/// JavaScript `parseInt(s, 10)`.
fn parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (sign, digits) = match t.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, t.strip_prefix('+').unwrap_or(t)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    digits[..end].parse::<i64>().ok().map(|n| sign * n)
}

/// `sanitizer/_size.js` with the defaults 1, 40 and 10.
fn size(raw: Option<&str>, s: &mut Sanitized) {
    let n = match raw.and_then(parse_int) {
        None => 10,
        Some(n) if n > 40 => {
            s.warnings.push("out-of-range integer 'size', using MAX_SIZE".into());
            40
        }
        Some(n) if n < 1 => {
            s.warnings.push("out-of-range integer 'size', using MIN_SIZE".into());
            1
        }
        Some(n) => n,
    };
    s.clean.insert("size".into(), json!(n));
}

const UNDEFINED: &str = "\u{0}undefined";

/// `sanitizer/_targets.js`.
fn targets(param: &str, raw: Option<&str>, map: &Mapping, s: &mut Sanitized) {
    let Some(raw) = raw else { return };
    let valid = TypeMapping::keys(map).join(",");
    let raw: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if raw.is_empty() {
        s.errors.push(format!("{param} parameter cannot be an empty string. Valid options: {valid}"));
        return;
    }
    let targets: Vec<String> = raw.split(',').map(str::to_lowercase).collect();
    let positive: Vec<&str> = targets.iter().filter(|t| !t.starts_with('-')).map(String::as_str).collect();
    let negative: Vec<&str> = targets.iter().filter_map(|t| t.strip_prefix('-')).collect();
    let before = s.errors.len();
    for t in positive.iter().chain(&negative) {
        if TypeMapping::get(map, t).is_none() {
            s.errors.push(format!("'{t}' is an invalid {param} parameter. Valid options: {valid}"));
        }
    }
    let expand = |ts: &[&str]| {
        let mut out: Vec<String> = Vec::new();
        for t in ts {
            // An unknown target expands to `undefined` in JavaScript: it stays in the lists as `UNDEFINED`.
            for e in TypeMapping::get(map, t).cloned().unwrap_or_else(|| vec![UNDEFINED.to_owned()]) {
                if !out.contains(&e) {
                    out.push(e);
                }
            }
        }
        out
    };
    let (pos, neg) = (expand(&positive), expand(&negative));
    let all = expand(&TypeMapping::keys(map));
    let start = if positive.is_empty() { all } else { pos.clone() };
    let fin: Vec<String> = start.into_iter().filter(|t| !neg.contains(t)).collect();
    if fin.is_empty() {
        s.errors.push(format!(
            "{param} contains positive and negative options in a combination that results in an empty list. Please chose a different combination"
        ));
    }
    s.clean.insert(format!("positive_{param}"), json!(pos));
    s.clean.insert(format!("negative_{param}"), json!(neg));
    if s.errors.len() == before {
        s.clean.insert(param.into(), json!(fin));
    }
}

fn list(s: &Sanitized, key: &str) -> Option<Vec<String>> {
    s.clean.get(key)?.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
}

/// `sanitizer/_address_layer_filter.js`, before any parse: the input is the text.
fn address_layer_filter(tm: &TypeMapping, s: &mut Sanitized) {
    const WARNING: &str = "performance optimization: excluding 'address' layer";
    if list(s, "positive_layers").is_some_and(|l| !l.is_empty()) {
        return;
    }
    let Some(input) = s.clean.get("text").and_then(Value::as_str) else { return };
    let words = input.split(|c: char| c.is_whitespace()).filter(|w| !w.is_empty()).count();
    let numeral = input.chars().any(|c| c.is_ascii_digit());
    if words >= 2 && numeral {
        return;
    }
    match list(s, "sources").filter(|l| !l.is_empty()) {
        None => {
            let layers = list(s, "layers").filter(|l| !l.is_empty()).unwrap_or_else(|| tm.layers.clone());
            s.clean.insert("layers".into(), json!(layers.into_iter().filter(|l| l != "address").collect::<Vec<_>>()));
            s.warnings.push(WARNING.into());
        }
        Some(sources) => {
            let mut source_layers: Vec<String> = Vec::new();
            for l in sources.iter().filter_map(|src| TypeMapping::get(&tm.layers_by_source, src)).flatten() {
                if !source_layers.contains(l) {
                    source_layers.push(l.clone());
                }
            }
            if source_layers.len() < 2 || !source_layers.iter().any(|l| l == "address") {
                return;
            }
            let possible: Vec<String> = source_layers.into_iter().filter(|l| l != "address").collect();
            let layers = match list(s, "layers").filter(|l| l.len() > 1) {
                Some(l) => l.into_iter().filter(|x| possible.contains(x)).collect(),
                None => possible,
            };
            s.clean.insert("layers".into(), json!(layers));
            s.warnings.push(WARNING.into());
        }
    }
}

/// `sanitizer/_sources_and_layers.js`.
fn sources_and_layers(tm: &TypeMapping, s: &mut Sanitized) {
    let (Some(layers), Some(sources)) = (list(s, "layers"), list(s, "sources")) else { return };
    let mut errors = Vec::new();
    let mut any = false;
    for source in &sources {
        let for_source = TypeMapping::get(&tm.layers_by_source, source);
        for layer in &layers {
            if for_source.is_some_and(|l| l.contains(layer)) {
                any = true;
            } else {
                errors.push(format!(
                    "You have specified both the `sources` and `layers` parameters in a combination that will return no results: the {source} source has nothing in the {layer} layer"
                ));
            }
        }
    }
    if !any {
        s.errors.extend(errors);
    }
}
