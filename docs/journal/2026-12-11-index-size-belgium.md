# Index size experiments: Belgium

Date: 2026-12-10 and 2026-12-11.

## Summary

This record measures the changes that make the PNeX Pelias Index smaller. Each experiment changes one thing in the schema or in the storage of the `doc` field. All the experiments use the same Places table and tantivy 0.27. The record gives the size per Partition and per field, the Build time, the peak memory, the latencies and the parity with the Oracle. It does not choose a change: the choices are in `run.md` §7 and `storage.md` §7.

## Method

| Item | Value |
|---|---|
| Machine | Intel Core Ultra 7 255H laptop, 16 CPUs, 62 GiB RAM, NVMe disk, platform profile `low-power`, governor `powersave` |
| Other load | The machine was not idle. The load average was 4 to 17 during the measures. Thus compare the latencies as ratios, not as absolute values. |
| Data | Files of 2026-12-03: `belgium-latest.osm.pbf`, 4 BOSA files of OA, WOF `admin-be` and `postalcode-be`. Places table built again with `ingest_all`: 96 + 192 MiB, 4,761,300 + 8,002,060 Places. |
| Code | `rustc 1.100.1`, `--release`. The flag `INDEX_EXP` selects the experiments (`crates/index/src/exp.rs`). |
| Build | `index_places`, two Partitions at the same time, one segment per Partition. `/usr/bin/time` gives the time and the peak memory. |
| Size | `index_exp size`: the files on the disk, and tantivy `space_usage()` per field. |
| Prefix queries | `index_exp prefix`: 1,000 prefixes of 1 to 6 letters. Each prefix is the start of the first word of a real Place name, after `peliasQuery`. One query asks the two Partitions. Second pass of two. |
| `/v1/place` | `index_exp place`: `lookup` and `stored` of 4,256 gids (one Place in 3,000). Latency on one thread, then throughput on 16 threads. |
| Parity | `compare_place` (4,256 Places), `compare_reverse` (300 points), `tools/compare_reverse.py 200` (276 requests through the example `serve`). |

Use these commands to do it again:

```sh
INDEX_EXP=e3,e5,e6 cargo run --release -p index --example index_places -- <places> <out>
INDEX_EXP=e3,e5,e6 cargo run --release -p index --example index_exp -- size <out>
```

## Experiments

| Name | `INDEX_EXP` | Change |
|---|---|---|
| E0 | (empty) | Baseline |
| E1 | `e1` | Edge n-gram fields with `IndexRecordOption::Basic`: no freqs, no positions |
| E2 | `e2` | No edge n-gram fields (`name_<lang>`, `parent_<pt>_ngram`). Prefix match on the term dictionary of `phrase_<lang>`. |
| E3z | `e3z` | Docstore compression zstd (level 3) in place of lz4 |
| E3 | `e3` | `doc` in postcard in place of JSON, docstore zstd |
| E4 | `e4` | `doc` out of tantivy: `docs.bin`, postcard records in zstd blocks of 16 KiB. The fast field `doc_ref` gives the block and the record. |
| E4r | `e4r` | Same as E4, with rkyv records and no compression. The read is zero-copy on the mmap. |
| E5 | `e5` | Doc ids sorted by `rank` = `popularity`, then `population`, descending (tantivy `sort_by_field`) |
| E6 | `e6` | No fieldnorms on the raw fields: `gid`, `parent_<pt>_id`, `layer`, `source`, `category`, `cell` |
| C1 | `e3,e5,e6` | Combination that keeps the edge n-grams |
| C2 | `e2,e3,e5,e6` | Combination with the smallest size |

## Size per field (E0)

The sum of the two Partitions, in MiB. The table drives the experiments.

| Group | Term dict | Postings | Positions | Fieldnorms | Fast | Total |
|---|---|---|---|---|---|---|
| Store (`doc`, JSON, lz4) | | | | | | 1,302 |
| Edge n-grams `parent_<pt>_ngram` | 0 | 421 | 30 | 194 | 0 | 645 |
| Edge n-grams `name_<lang>` | 8 | 358 | 75 | 12 | 0 | 453 |
| Raw: `parent_<pt>_id`, `layer`, `source`, `category` | 0 | 49 | 0 | 230 | 2 | 281 |
| `parent_<pt>` | 0 | 67 | 4 | 194 | 0 | 264 |
| Raw: `gid` | 153 | 45 | 0 | 12 | 0 | 209 |
| Fast: `lat`, `lon`, `popularity`, `population` | 0 | 0 | 0 | 0 | 176 | 176 |
| `address_*` | 2 | 85 | 10 | 48 | 0 | 145 |
| `cell` | 6 | 93 | 0 | 12 | 0 | 112 |
| `phrase_<lang>` | 3 | 75 | 14 | 12 | 0 | 104 |
| **All** | 172 | 1,192 | 132 | 714 | 179 | 3,691 |

What the table shows:

- The store is 35 % of the Index. The edge n-grams are 30 %.
- The fieldnorms are 19 %. tantivy writes one byte per document for each indexed field. This includes the raw fields and the fields with no value. 9 of the 16 placetypes have no Belgian Place. Each of them costs 3 × 12 MiB. Elasticsearch keeps no norms for keyword fields.
- The term dictionary of `gid` is 135 MiB in `open`. The OA gids are long (`openaddresses:address:be/vlg/bosa-region-flanders-nl:…`).
- The `lat` and `lon` fast fields use 144 MiB as `f64`.

## Results

Size in MiB, `odbl` + `open`. The `/v1/place` latency is the p50 on one thread. The throughput uses 16 threads.

| Name | `odbl` | `open` | Total | vs E0 | Build | Peak memory | `/v1/place` p50 | `/v1/place` per second |
|---|---|---|---|---|---|---|---|---|
| E0 | 1,331 | 2,364 | 3,696 | | 425 s | 5.3 GiB | 22 µs | 183,000 |
| E1 | 1,255 | 2,259 | 3,513 | −5 % | 478 s | 5.0 GiB | 31 µs | 247,000 |
| E2 | 869 | 1,713 | 2,582 | −30 % | 395 s | 4.7 GiB | 30 µs | 254,000 |
| E3z | 1,208 | 2,100 | 3,309 | −10 % | 398 s | 5.1 GiB | 41 µs | 204,000 |
| E3 | 1,164 | 2,020 | 3,185 | −14 % | 324 s | 5.0 GiB | 36 µs | 192,000 |
| E4 | 1,130 | 1,974 | 3,103 | −16 % | 328 s | 4.6 GiB | 33 µs | 218,000 |
| E4r | 4,583 | 8,030 | 12,613 | +241 % | 493 s | 4.6 GiB | see below | see below |
| E5 | 1,324 | 2,366 | 3,690 | 0 % | 462 s | 5.3 GiB | 25 µs | 266,000 |
| E6 | 1,236 | 2,204 | 3,440 | −7 % | 425 s | 5.1 GiB | 21 µs | 238,000 |
| C1 | 1,061 | 1,863 | 2,923 | −21 % | 366 s | 4.8 GiB | 48 µs | 183,000 |
| C2 | 611 | 1,213 | 1,825 | −51 % | 265 s | 4.5 GiB | 45 µs | 113,000 |

Notes on the results:

- E1 removes the positions of the edge n-grams (124 → 28 MiB) and a part of the postings. The postings of the edge n-grams stay (about 740 MiB).
- E3z: store 1,302 → 915 MiB. E3: store → 791 MiB. postcard makes the decode faster than JSON, and this pays for the zstd decompression.
- E4: `docs.bin` is 615 MiB (183 + 433), and the tantivy store keeps 49 MiB of empty documents and offsets.
- E4r: `docs.bin` is 10,110 MiB, 16 times the zstd file: about 830 bytes per Place. An rkyv record keeps relative pointers, alignment and the archived maps, with no compression.
- E5: tantivy 0.27 still has `sort_by_field`. After the merge into one segment, the doc ids are in `rank` order: 0 breaks, against 148,245 in E0. The size does not change.
- E6: −255 MiB. The fieldnorms of `parent_<pt>` and of the empty placetypes stay.
- The open time of the two Partitions plus one lookup is 1 to 40 ms, with the page cache warm. This measure does not show a cold start.
- E4 and E4r read the `doc_ref` fast field. The open of this column takes 0.5 ms on the full `open` Partition, so the read keeps it open per segment. The open of `lat` and `lon` takes 2 µs: `/v1/reverse` does not have this cost.
- The disk had no space for a second full E4r. Thus E4 and E4r were compared on the first 2,000,000 Places of each Partition:

| Name | `docs.bin` | `/v1/place` p50 | p95 | per second, 16 threads | decode of one Place |
|---|---|---|---|---|---|
| E4 | 176 MiB | 33 µs | 40 µs | 252,000 | 33 µs |
| E4r | 3,000 MiB | 18 µs | 20 µs | 394,000 | 17 µs |

- E4r gives 56 % more `/v1/place` requests per second, for 17 times the disk space of `docs.bin`. Most of the 17 µs is the build of the output JSON, not the read of the record.
- C2 gives 113,000 lookups per second because the load average went up to 15 during that measure.

### Prefix queries

The latency of one prefix query on the two Partitions, top 10 by score. The values come from E0. The other Builds give the same values within the noise.

| Method | Field | p50 | p95 | p99 |
|---|---|---|---|---|
| `TermQuery` on the edge n-gram | `name_default` | 76 µs | 217 µs | 237 µs |
| `FuzzyTermQuery::new_prefix`, distance 0 | `phrase_default` | 4,328 µs | 29,657 µs | 30,055 µs |
| `RegexQuery` `<prefix>.*` | `phrase_default` | 4,343 µs | 29,647 µs | 30,011 µs |
| `FuzzyTermQuery::new_prefix`, distance 1 | `phrase_default` | 24,350 µs | 280,745 µs | 281,721 µs |

- The prefix on the term dictionary is 57 times slower at p50 and 137 times slower at p95 than the edge n-gram. A short prefix expands to many terms, and the query must merge all their postings.
- With a typo (distance 1), the p95 is 281 ms.
- First 10 doc ids, no score (the early stop of E5): 2 µs with the edge n-gram, 1,694 µs with the prefix of distance 0.

### Early stop (E5)

When the doc ids are in `rank` order, the first 10 matches of a query are the 10 most important Places. With the edge n-gram, the first 10 matches take 3 µs, against 96 µs for the top 10 by score (C1). This applies only to an order by importance. The Pelias autocomplete order is the BM25 score combined with `popularity` and `population`. Thus an early stop gives other results than the Oracle.

## Parity

| Name | `compare_place` | `compare_reverse` (same distances) | `compare_reverse.py` (same, same in another order, same distances) |
|---|---|---|---|
| E0 | 4,256 / 4,256 | 300 / 300 | 228, 237, 273 / 276 |
| E1 | 4,256 / 4,256 | 300 / 300 | 227, 237, 269 / 276 |
| E2 | 4,256 / 4,256 | 300 / 300 | 232, 239, 270 / 276 |
| E3z | 4,256 / 4,256 | 300 / 300 | 228, 238, 270 / 276 |
| E3 | 4,256 / 4,256 | 300 / 300 | 227, 235, 273 / 276 |
| E4 | 4,256 / 4,256 | 300 / 300 | 227, 236, 274 / 276 |
| E4r | 4,256 / 4,256 | 300 / 300 | 228, 239, 271 / 276 |
| E5 | 4,256 / 4,256 | 300 / 300 | 223, 238, 273 / 276 |
| E6 | 4,256 / 4,256 | 300 / 300 | 226, 237, 273 / 276 |
| C1 | 4,256 / 4,256 | 300 / 300 | 224, 234, 274 / 276 |
| C2 | 4,256 / 4,256 | 300 / 300 | 224, 237, 269 / 276 |

- No experiment changes `/v1/place` or the distances of `/v1/reverse`.
- The values of `compare_reverse.py` change from one Build to the next, also for E1, which does not change the fields of reverse. When two Places are at the same distance, the result depends on the doc id order. With several indexing threads, this order changes at each Build. The old record (226, 238) is in the same range.
- `/v1/autocomplete` is not ported (`run.md` §7). Thus this record has no autocomplete parity for E1, E2 and E5.

## E2: what a prefix query on the term dictionary can lose

`peliasPhrase` and `peliasIndexOneEdgeGram` have the same steps, the same synonym sets and the same `remove_ordinals`. Only the edge n-gram step is different. Thus `phrase_<lang>` holds the full words of all the grams. A prefix query on `phrase_<lang>` can lose these behaviours:

1. Score: the automaton query of tantivy gives the same score to all its matches. The edge n-gram gives a BM25 score per gram, with the gram frequency and the field length.
2. Phrase: for more than one word, Pelias uses a phrase match on the edge n-gram field, which needs positions. The equivalent is a `PhrasePrefixQuery` on `phrase_<lang>`. This record did not measure it.
3. Length: `peliasIndexOneEdgeGram` keeps the grams of 1 to 24 characters. A prefix longer than 24 characters finds no gram in the Oracle, but the term dictionary finds the word.
4. Admin fields: `parent_<pt>_ngram` uses the name synonym sets of `peliasIndexOneEdgeGram`. `parent_<pt>` uses `peliasAdmin` (fewer sets and `word_delimiter`). A prefix query on `parent_<pt>` thus finds other tokens.
5. Typo: a distance of 1 finds Places that Pelias does not find.
6. Latency: see the prefix table. A prefix of 1 or 2 letters is the slowest case.
