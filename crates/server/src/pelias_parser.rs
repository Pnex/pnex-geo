//! The `search_pelias_parser` query of `pelias/api` (`query/search_pelias_parser.js`, `query/text_parser_pelias.js`):
//! the last step of `/v1/search`, when libpostal, the ids search and the Fallback query give nothing.

use analysis::Analyzer;
use index::search as q;
use index::tantivy::query::{DisjunctionMaxQuery, Query};
use index::tantivy::schema::Schema;
use serde_json::{Map, Value};

use crate::{Data, search};

/// The `parent` fields of `admin_multi_match` that have an `admin:<placetype>:field` in `search_defaults.js`.
/// shortcut: no `region_a` (the index has no `_a` field); add it with the ids of the abbreviations, as `fallback::admin`.
const ADMIN: [&str; 7] = ["country", "region", "county", "localadmin", "locality", "borough", "neighbourhood"];

/// The query for `parsed_text` (`subject`, `housenumber`, `street`, `cross_street`, `postcode`, `admin`) and the text.
pub fn query(data: &Data, schema: &Schema, clean: &Map<String, Value>, t: &Map<String, Value>, text: &str) -> Option<Box<dyn Query>> {
    let get = |k: &str| t.get(k).and_then(Value::as_str).filter(|v| !v.is_empty());
    let subject = get("subject").unwrap_or(text);
    let cross = get("cross_street").is_some();
    // `match:main` must match. The other views add to the score.
    let main = q::match_min(schema, "phrase_default", Analyzer::Query, subject, q::pelias_main, 1.0);
    let mut should: Vec<Box<dyn Query>> = Vec::new();
    should.extend(q::phrase(schema, "phrase_default", Analyzer::Phrase, subject, 2, 1.0));
    let any = |_: usize| 1;
    should.extend(get("housenumber").and_then(|v| q::match_min(schema, "address_number", Analyzer::Housenumber, v, any, 2.0)));
    if !cross {
        should.extend(get("street").and_then(|v| q::match_min(schema, "address_street", Analyzer::Query, v, any, 5.0)));
        should.extend(get("postcode").and_then(|v| q::match_min(schema, "address_zip", Analyzer::Zip, v, any, 20.0)));
    }
    if let Some(admin) = get("admin") {
        // `multi_match` of type `best_fields`: the best field gives the score.
        let fields: Vec<Box<dyn Query>> =
            ADMIN.iter().filter_map(|pt| q::match_min(schema, &format!("parent_{pt}"), Analyzer::Admin, admin, any, 1.0)).collect();
        if !fields.is_empty() {
            should.push(Box::new(DisjunctionMaxQuery::new(fields)));
        }
    }
    search::query(vec![main], should, search::filters(data, schema, clean))
}

#[cfg(test)]
mod tests {
    #[test]
    fn minimum_should_match() {
        let n: Vec<usize> = (0..=8).map(index::search::pelias_main).collect();
        assert_eq!(n, [0, 1, 1, 2, 3, 4, 5, 6, 6]);
    }
}
