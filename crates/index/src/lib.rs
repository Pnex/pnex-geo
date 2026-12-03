//! The Index: the tantivy search index of one Partition of the Places table
//! (`docs/architecture/run.md` §6.3, D6, D29).

use std::path::Path;

use analysis::Analyzer;
use model::Place;
use tantivy::schema::{FAST, Field, INDEXED, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions};
use tantivy::tokenizer::{Token, TokenStream, Tokenizer};
use tantivy::{Index, IndexWriter, TantivyDocument};

pub mod place;
pub mod reverse;

pub use tantivy;

/// The `parent.*` placetypes of the Pelias schema.
pub const PLACETYPES: [&str; 16] = [
    "continent", "ocean", "empire", "country", "dependency", "marinearea", "macroregion", "region", "macrocounty",
    "county", "macrohood", "borough", "locality", "localadmin", "neighbourhood", "postalcode",
];

/// One Pelias Analyzer as a tantivy tokenizer, registered under its Elasticsearch name.
#[derive(Clone)]
pub struct Pelias(pub Analyzer);

pub struct Stream {
    tokens: Vec<Token>,
    next: usize,
}

impl Tokenizer for Pelias {
    type TokenStream<'a> = Stream;
    fn token_stream<'a>(&'a mut self, text: &'a str) -> Stream {
        // shortcut: offsets are the whole text, no highlight uses them; compute them if a route needs them.
        let tokens = analysis::analyze(self.0, text)
            .into_iter()
            .map(|t| Token { offset_from: 0, offset_to: text.len(), position: t.position as usize, text: t.text, position_length: 1 })
            .collect();
        Stream { tokens, next: 0 }
    }
}

impl TokenStream for Stream {
    fn advance(&mut self) -> bool {
        self.next += 1;
        self.next <= self.tokens.len()
    }
    fn token(&self) -> &Token {
        &self.tokens[self.next - 1]
    }
    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokens[self.next - 1]
    }
}

const ANALYZERS: [Analyzer; 8] = [
    Analyzer::Query,
    Analyzer::Zip,
    Analyzer::Unit,
    Analyzer::Housenumber,
    Analyzer::Phrase,
    Analyzer::Street,
    Analyzer::Admin,
    Analyzer::IndexOneEdgeGram,
];

/// Registers the Pelias Analyzers on an Index. Call it after each create or open.
pub fn register(index: &Index) {
    for a in ANALYZERS {
        index.tokenizers().register(a.name(), Pelias(a));
    }
}

fn text(analyzer: Analyzer) -> TextOptions {
    TextOptions::default().set_indexing_options(
        TextFieldIndexing::default().set_tokenizer(analyzer.name()).set_index_option(IndexRecordOption::WithFreqsAndPositions),
    )
}

/// The schema of §6.3 for the languages `langs` (`default` first).
pub fn schema(langs: &[&str]) -> Schema {
    let mut b = Schema::builder();
    b.add_text_field("gid", STRING);
    for lang in langs {
        b.add_text_field(&format!("name_{lang}"), text(Analyzer::IndexOneEdgeGram));
        b.add_text_field(&format!("phrase_{lang}"), text(Analyzer::Phrase));
    }
    b.add_text_field("address_number", text(Analyzer::Housenumber));
    b.add_text_field("address_street", text(Analyzer::Street));
    b.add_text_field("address_zip", text(Analyzer::Zip));
    b.add_text_field("address_unit", text(Analyzer::Unit));
    for pt in PLACETYPES {
        b.add_text_field(&format!("parent_{pt}"), text(Analyzer::Admin));
        b.add_text_field(&format!("parent_{pt}_ngram"), text(Analyzer::IndexOneEdgeGram));
        b.add_text_field(&format!("parent_{pt}_id"), STRING);
    }
    b.add_f64_field("lat", FAST);
    b.add_f64_field("lon", FAST);
    b.add_u64_field("popularity", FAST);
    b.add_u64_field("population", FAST);
    for f in ["layer", "source", "category"] {
        b.add_text_field(f, STRING | FAST);
    }
    b.add_bytes_field("doc", STORED);
    // D7: the S2 Cells of the center, one per level of `reverse::LEVELS`.
    b.add_u64_field("cell", INDEXED);
    b.build()
}

/// The Index document of one Place.
pub fn document(schema: &Schema, place: &Place) -> TantivyDocument {
    let f = |name: &str| -> Field { schema.get_field(name).expect("field of the schema") };
    let mut d = TantivyDocument::new();
    d.add_text(f("gid"), place.gid.to_string());
    for (lang, names) in &place.name {
        if let (Ok(name), Ok(phrase)) = (schema.get_field(&format!("name_{lang}")), schema.get_field(&format!("phrase_{lang}"))) {
            for n in names {
                d.add_text(name, n);
                d.add_text(phrase, n);
            }
        }
    }
    if let Some(a) = &place.address {
        for (field, values) in [("address_number", &a.number), ("address_street", &a.street), ("address_zip", &a.zip), ("address_unit", &a.unit)] {
            for v in values {
                d.add_text(f(field), v);
            }
        }
    }
    for (pt, refs) in &place.parent {
        let (Ok(name), Ok(ngram), Ok(id)) = (
            schema.get_field(&format!("parent_{pt}")),
            schema.get_field(&format!("parent_{pt}_ngram")),
            schema.get_field(&format!("parent_{pt}_id")),
        ) else {
            continue;
        };
        for r in refs {
            d.add_text(name, &r.name);
            d.add_text(ngram, &r.name);
            d.add_text(id, &r.id);
        }
    }
    d.add_f64(f("lat"), place.center.y());
    d.add_f64(f("lon"), place.center.x());
    d.add_u64(f("popularity"), place.popularity.into());
    d.add_u64(f("population"), place.population.into());
    d.add_text(f("layer"), place.layer().as_str());
    d.add_text(f("source"), &place.gid.source);
    for c in &place.category {
        d.add_text(f("category"), c);
    }
    for c in reverse::cells(place.center.y(), place.center.x()) {
        d.add_u64(f("cell"), c);
    }
    d.add_bytes(f("doc"), &stored(place));
    d
}

/// The stored form of a Place: JSON, with the field names of the Places table.
fn stored(p: &Place) -> Vec<u8> {
    let bbox = p.bbox.map(|r| [r.min().x, r.min().y, r.max().x, r.max().y]);
    let v = serde_json::json!({
        "gid": p.gid.to_string(),
        "name": p.name,
        "address": p.address,
        "center": [p.center.x(), p.center.y()],
        "bbox": bbox,
        "parent": p.parent,
        "category": p.category,
        "addendum": p.addendum,
        "popularity": p.popularity,
        "population": p.population,
        "license": p.license,
    });
    serde_json::to_vec(&v).expect("JSON of a Place")
}

/// Creates the Index in `dir` and returns its writer. `dir` must be empty.
pub fn create(dir: &Path, langs: &[&str]) -> tantivy::Result<(Index, IndexWriter)> {
    let index = Index::create_in_dir(dir, schema(langs))?;
    register(&index);
    // 1 GiB in all, split over the indexing threads of tantivy.
    let writer = index.writer(1 << 30)?;
    Ok((index, writer))
}

/// Merges all the segments into one, after the last commit: a query then reads one term dictionary per field.
pub fn merge(index: &Index, writer: IndexWriter) -> tantivy::Result<()> {
    // The background merges change the segments: wait for them, then merge with a new writer.
    writer.wait_merging_threads()?;
    let mut writer: IndexWriter = index.writer(1 << 30)?;
    let ids = index.searchable_segment_ids()?;
    if ids.len() > 1 {
        writer.merge(&ids).wait()?;
    }
    writer.wait_merging_threads()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tantivy::collector::TopDocs;
    use tantivy::query::TermQuery;
    use tantivy::{Term, schema::Value};

    fn place(gid: &str, name: &str, street: &str) -> Place {
        let mut p = Place::from_pelias_json(&format!(
            r#"{{"_id":"{gid}","_source":{{"source":"openstreetmap","layer":"{}","source_id":"{}","name":{{"default":"{name}"}},"center_point":{{"lon":4.35,"lat":50.85}}}}}}"#,
            gid.split(':').nth(1).unwrap(),
            gid.split(':').nth(2).unwrap()
        ))
        .unwrap();
        p.address = Some(model::AddressParts { street: vec![street.into()], number: vec!["12a".into()], ..Default::default() });
        p
    }

    #[test]
    fn index_and_find() {
        let index = Index::create_in_ram(schema(&["default"]));
        register(&index);
        let s = index.schema();
        let mut w: IndexWriter = index.writer(15_000_000).unwrap();
        w.add_document(document(&s, &place("openstreetmap:venue:1", "Grand Café", "Sint-Pieterstraat"))).unwrap();
        w.add_document(document(&s, &place("openstreetmap:venue:2", "Église Saint-Gilles", "St. Paul Street"))).unwrap();
        w.commit().unwrap();
        let searcher = index.reader().unwrap().searcher();
        let find = |field: &str, term: &str| -> Vec<String> {
            let q = TermQuery::new(Term::from_field_text(s.get_field(field).unwrap(), term), IndexRecordOption::Basic);
            let mut gids: Vec<String> = searcher
                .search(&q, &TopDocs::with_limit(10).order_by_score())
                .unwrap()
                .into_iter()
                .map(|(_, a)| {
                    let d: TantivyDocument = searcher.doc(a).unwrap();
                    let doc = d.get_first(s.get_field("doc").unwrap()).unwrap().as_bytes().unwrap().to_vec();
                    serde_json::from_slice::<serde_json::Value>(&doc).unwrap()["gid"].as_str().unwrap().to_owned()
                })
                .collect();
            gids.sort();
            gids
        };
        assert_eq!(find("name_default", "caf"), ["openstreetmap:venue:1"]); // edge n-gram + folding
        assert_eq!(find("phrase_default", "eglise"), ["openstreetmap:venue:2"]);
        assert_eq!(find("address_street", "sankt"), ["openstreetmap:venue:2"]); // synonym at index time
        assert_eq!(find("address_number", "12"), ["openstreetmap:venue:1", "openstreetmap:venue:2"]);
        assert_eq!(find("layer", "venue").len(), 2);
    }
}
