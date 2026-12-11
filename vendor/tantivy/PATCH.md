# tantivy 0.27.0, patched for pnex-geo

This is the source of the crate `tantivy` 0.27.0 from crates.io (`src`, `Cargo.toml` without the examples, tests and benches), with one change:

- `src/postings/postings_writer.rs` `index_text`: the field length (fieldnorm) does not count a token at the position of the previous token. Lucene does the same with `discountOverlaps` (the default of `BM25Similarity`). The total number of tokens of the field, thus `avgdl`, still counts all the tokens, as Lucene `sumTotalTermFreq`.

To update tantivy, copy the new version, then apply the same change. Build the Index again after a change of this crate.
