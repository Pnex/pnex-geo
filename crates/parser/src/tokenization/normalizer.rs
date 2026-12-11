//! Port of `tokenization/normalizer.js` with the options of the `WhosOnFirstClassifier`
//! (`lowercase`, `removeAccents`, `removeHyphen`).

use super::split::is_js_space;
use crate::resources;

pub fn normalize(value: &str) -> String {
    let value = value.trim_matches(is_js_space).to_lowercase();
    resources::remove_accents(&value).replace('-', " ")
}
