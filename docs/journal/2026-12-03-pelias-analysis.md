# 2026-12-03: analysis of the Pelias code

Code read: shallow clones of the `pelias/*` repositories on 2026-12-03. Paths are relative to each repository. This record gives the behaviour that pelias-rust must copy for parity, with its location in the Pelias code.

## 1. Index schema (`schema/`)

### 1.1 Fields

The root mapping is `dynamic: 'strict'`. `_source` excludes `shape` and `phrase`. All text fields use BM25 with k1 = 1.2 and b = 0.75 (`settings.js:15-20`), the same values as the tantivy defaults.

| Field | Index analyzer | Search analyzer | Note |
|---|---|---|---|
| `source`, `layer` | keyword | — | doc_values |
| `name.<lang>` | `peliasIndexOneEdgeGram` | `peliasQuery` | dynamic template |
| `phrase.<lang>` | `peliasPhrase` | `peliasQuery` | `phrase` = copy of `name` |
| `address_parts.name` | keyword | keyword | exact, case-sensitive |
| `address_parts.unit` | `peliasUnit` | `peliasUnit` | |
| `address_parts.number` | `peliasHousenumber` | `peliasHousenumber` | |
| `address_parts.street`, `cross_street` | `peliasStreet` | `peliasQuery` | |
| `address_parts.zip` | `peliasZip` | `peliasZip` | |
| `parent.<placetype>`, `parent.<placetype>_a` | `peliasAdmin` | `peliasAdmin` | sub-field `.ngram` (edge n-gram) |
| `parent.country_a` | `peliasIndexCountryAbbreviation` | `peliasQuery` | sub-field `.ngram` |
| `parent.postalcode`, `_a` | `peliasZip` | `peliasZip` | sub-field `.ngram` |
| `parent.<placetype>_id`, `_source` | keyword | — | not in doc_values |
| `center_point` | geo_point | — | |
| `shape` | geo_shape | — | not returned |
| `bounding_box` | keyword, not indexed | — | JSON string |
| `source_id`, `category` | keyword | — | |
| `population`, `popularity` | long, null = 0 | — | |
| `addendum.<ns>` | stored only | — | JSON string |

Parent placetypes (15): `continent ocean empire country dependency marinearea macroregion region macrocounty county locality borough localadmin neighbourhood postalcode`. The layers `macrohood`, `microhood` and `disputed` have no parent fields.

### 1.2 Analysis chain (`schema/settings.js`)

- Tokenizer: pattern `[\s,/\\-]+` (whitespace, comma, `/`, `\`, ASCII hyphen).
- Char filters: `punctuation` (delete the chars of `schema/punctuation.js`, keep `-` and `&`), then ICU NFKC. `alphanumeric` (`[^a-zA-Z0-9]` → "") for zip and unit. `numeric` (`[^0-9]` → " ") for the house number.
- Filters: `lowercase`, `trim`, `icu_folding`, `remove_ordinals` (`26th` → `26`), edge n-gram 1 to 24, `unique_only_same_position`, `notnull`, `word_delimiter` (admin only).
- **Synonyms only at index time.** The search analyzer `peliasQuery` has no synonyms. Four multiplexers (street, name, admin, country code) put each synonym at the position of the original token. The expansion is not transitive across files.
- All the synonym files contain single-token groups only. Thus the `multiword` filters do nothing, and no synonym graph is necessary.

| Analyzer | Chain |
|---|---|
| `peliasQuery` | tokenizer, lowercase, fold, remove_ordinals, unique, notnull |
| `peliasIndexOneEdgeGram` | tokenizer, lowercase, name synonyms, fold, remove_ordinals, edge n-gram 1-24, unique, notnull |
| `peliasPhrase` | the same without edge n-gram |
| `peliasStreet` | tokenizer, lowercase, street synonyms, fold, remove_ordinals, unique, notnull |
| `peliasAdmin` | tokenizer, lowercase, admin synonyms, fold, word_delimiter, unique, notnull |
| `peliasZip`, `peliasUnit` | keep `[A-Za-z0-9]`, NFKC, one token, lowercase, fold |
| `peliasHousenumber` | `[^0-9]` → space, standard tokenizer (`101a` → `101`) |

| Synonym files (`schema/synonyms/`) | Lines |
|---|---|
| street types | en 373, usps 195, fr 129, es 96, de 20 |
| directionals, personal titles, place names | en, de, es, fr |
| british/american English | 257 |
| ISO 3166 country codes | 249 |
| ampersand | 22 |
| `custom_*` | empty |

### 1.3 Model (`model/Document.js`)

- Gid = `source:layer:id`, with the id **not lowercased**. `source_id` is lowercased.
- `setName` removes URLs, then trims. One name is a string, and an alias makes it an array with the display name first.
- `parent` = 4 aligned arrays per placetype (`X`, `X_id`, `X_a`, `X_source`). `addParentValue` skips a value that is already in the array, and this can misalign the arrays.
- `center_point` is rounded to 6 decimals. `bounding_box` rejects boxes across the antimeridian.
- `popularity` and `population` equal to 0 are not written.
- Post scripts, in this order:
  1. intersection aliases;
  2. separable street names in DEU, CHE, AUT, NLD (`Grolmanstraße` ↔ `Grolman Straße`);
  3. Dutch postcodes with and without the space;
  4. house number without leading zeros;
  5. deduplication of the aliases;
  6. removal of the `name.<lang>` values equal to `name.default`;
  7. minimum popularity 9000 for `postalcode`;
  8. JSON patch files.

### 1.4 Config defaults (`config/config/defaults.json`)

| Source | Layers |
|---|---|
| `openstreetmap` (osm) | address, venue, street |
| `openaddresses` (oa) | address |
| `geonames` (gn) | country, macroregion, region, county, localadmin, locality, borough, neighbourhood, venue |
| `whosonfirst` (wof) | continent, empire, country, dependency, macroregion, region, locality, localadmin, macrocounty, county, macrohood, borough, neighbourhood, microhood, disputed, venue, postalcode, ocean, marinearea |

The default of `imports.adminLookup.usePostalCities` is true. Then a table from postcode to city replaces the borough or the locality.

### 1.5 tantivy plan

- tantivy has no char filters: run the punctuation removal and NFKC on the string before the tokenizer.
- Custom filters to write: synonym multiplexer (same position), edge n-gram filter (per char), `remove_ordinals`, `unique_only_same_position`, `word_delimiter`, ICU folding with non-ASCII digits.
- One tokenizer per field: analyze the query in our code with the search analyzer, then build `TermQuery` and `PhraseQuery`. Do not use the tantivy `QueryParser`.
- `name.*` and `phrase.*`: one field per language of a fixed list, or two JSON fields.
- `geo_shape`: not in tantivy. The admin polygons stay in the `admin` crate.
- Difficult parts: exact ICU folding, `word_delimiter`, the CJK/Thai tokenizer option, the parent array quirks.

## 2. Airmail (`ellenhp/airmail`)

About 3.2k lines of Rust, MIT OR Apache-2.0, tantivy 0.22, one commit in the clone. The README says "very early days".

- One `content` text field for all the text (name, address, admin names). Thus a name match and an admin match have the same weight.
- No popularity, no layer, no focus point, no reverse, no streets, no admin results, no relations, no query parser. Fixed top 10.
- Geo: S2 parent cells as u64 terms (`poi.rs:98-103`). A bbox becomes a union of `TermQuery` on these cells (`index.rs:303-335`).
- Remote index: crate `tantivy-uffd` (Linux userfaultfd, plain HTTP range reads in 2 MiB chunks, memory LRU). No S3 signature, no disk tier. Otherwise local `MmapDirectory` only.
- Before a remote search, it runs each sub-query alone with a `Count` collector to fill the cache in parallel (`index.rs:217-282`).
- Admin lookup: R-tree on WOF polygons, but with an envelope test only and no `Contains` test (`pip_tree.rs:128-141`). Thus it can give a wrong Admin area.

Ideas to keep: S2 cell terms, a cache warm-up before the search, one merged segment, street type expansion at index time.

## 3. Importers

### 3.1 OSM (`openstreetmap/`, `pbf2json/`)

Tag filter (`openstreetmap/config/features.js:14-60`):
- Addresses: `addr:housenumber+addr:street`, `addr:housenumber+addr:place`.
- Venues: `amenity`, `building`, `shop`, `office`, `public_transport`, `cuisine`, `sport`, `natural`, `tourism`, `leisure`, `historic`, `man_made`, `landuse`, `waterway`, `aerialway`, `craft`, `military`, `brand`, `healthcare`, each with `+name`. Also some `railway`, `aeroway`, `highway=pedestrian+area=yes` and `place=square` values.
- Grammar: `,` = OR, `+` = AND, `k~v` = exact value. The match is case-sensitive, on the raw tags.

pbf2json (Go):
- Three passes over a PBF sorted nodes → ways → relations. A relation must have one way member or more. No super-relations.
- Node store in LevelDB: 12 bytes per node, plus 1 byte for `entrance` and `wheelchair`. The lat and the lon are float64 values cut to 6 bytes, so the precision is lower.
- Way point: the main entrance if it exists. Else, for a closed way, the spherical centroid after the removal of collinear vertices (tolerance 1e-2). Else, the point at half the length.
- Relation point: the member way with the largest bbox. The loop stops at the first missing way (`break`, not `continue`). `admin_centre` replaces the point for `boundary=administrative`.
- Output: JSON lines with the tags in alphabetical key order. This order has an effect on the names and on the zip.

Import steps, in order (`stream/importPipeline.js:98-115`):

```mermaid
---
config:
  layout: elk
---
flowchart LR
    doc[Document] --> place[addr:place as street]
    place --> tags[Tag mapper]
    tags --> addr[Address extractor]
    addr --> venue[Venue filter]
    venue --> bl[Blacklist]
    bl --> cat[Categories]
    cat --> add[Addendum]
    add --> pop[Popularity]
    pop --> pip[Admin lookup]
    pip --> es[Elasticsearch]
```
- Names: `name`, `loc_name`, `alt_name`, `short_name` go to `default`. `name:<iso639-1>` goes to the language. A `;` separates the aliases.
- Default name fallback: `official_name`, `int_name`, `nat_name`, `reg_name`, `name:en`, then the only 2-letter language name.
- Zip: the last zip key in alphabetical order wins (`tiger:zip_right` before `addr:postcode`).
- Street: the first `northwest`/`northeast`/`southwest`/`southeast` becomes `NW`/`NE`/`SW`/`SE`.
- Airports with `iata`: aliases `IATA` and `IATA Airport`.
- Address extractor: one `address` document per house number of a `;` list. The venue document stays only if it has a name.
- Popularity (`config/popularity_map.js`): sum of the key and value scores. An address gets 1000 if the sum is 10000 or more.
- No deduplication.

### 3.2 OpenAddresses (`openaddresses/`)

- Input: CSV or GeoJSON lines, Point only. Download with a token (batch API) or with the global ZIP files.
- **No license processing.**
- Id: MD5 of LON, LAT (7 decimals), STREET, NUMBER, UNIT (lowercase, collapsed spaces). An absent key gives `\0`. The id keeps the first 16 hex chars. Gid = `openaddresses:address:<file path>:<hash>`.
- Valid record: LON, LAT, NUMBER and STREET not empty, no `NULL`/`UNDEFINED`/`UNAVAILABLE`, not at 0/0.
- Street cleanup `cleanup_v2` for `us`, `ca`, `gb`, `ie`, `au`, `nz` (street type and directional expansion with the USPS dictionary). A simpler cleanup for the other countries.
- AU/NZ: unit split (`2/14`). US/CA: drop a house number of zeros only.
- Unit, city and district are not indexed. No deduplication, not even with OSM.

### 3.3 Who's On First (`whosonfirst/`)

- Input: `data.geocode.earth/wof/dist/sqlite/` files.
- Layer = `wof:placetype`. No venues.
- Filter: not deprecated, not superseded, `mz:is_current` ≠ 0, a name, not at 0/0.
- Default name: `wof:label`, else `wof:name`. Exceptions for US/CA counties and FR regions and counties.
- Population: the first value ≥ 0 in a list of 11 properties (`mz:population`, `wof:population`, …). Popularity: `misc:photo_sum`.
- Point: `lbl:*`, else `geom:*`.
- Hierarchy: only the first `wof:hierarchy`. The parents come from a memory cache of the records already read, so a parent in a later file is missed.

### 3.4 Geonames and polylines

- Geonames: feature code → layer table (`PCLI` → country, `ADM1` → region, `PPL*` → locality, other codes → venue). Overrides for GB, ES, IT and FR. The name is split on `[,#/]`.
- Polylines: one street document per OSM road (from `pbf streets` or Valhalla). Gid = `openstreetmap:street:polyline:<n>` with a counter, so the gid changes between two imports. No merge of road segments with the same name.

### 3.5 Docker orchestration (`docker/`)

```mermaid
---
config:
  layout: elk
---
flowchart LR
    es[Start Elasticsearch] --> idx[Create index]
    idx --> dl[Download, parallel]
    dl --> prep[Prepare: polylines, placeholder, interpolation]
    prep --> wof[Import WOF]
    wof --> oa[OA]
    oa --> osm[OSM]
    osm --> pl[polylines]
    pl --> gn[Geonames]
    gn --> csv[transit, CSV]
```

The imports run in sequence. Each importer loads the admin polygons again.

Planet (`projects/planet/README.md`): 600 GB disk minimum, 16 GB RAM, 16 cores. Recommended: NVMe, 48 GB RAM, 36 cores. About 16 h on 36 cores, up to 72 h on a small machine. Interpolation data: about 176 GB.

### 3.6 Gid rules

| Source | Gid |
|---|---|
| OSM venue | `openstreetmap:venue:{node,way,relation}/<id>` |
| OSM address | `openstreetmap:address:<type>/<id>`, then `…/<i>` for the house number i ≥ 1 |
| OSM street | `openstreetmap:street:polyline:<n>` (not stable) |
| OA | `openaddresses:address:<file path>:<md5 16 hex>` |
| WOF | `whosonfirst:<placetype>:<id>` |
| Geonames | `geonames:<layer>:<id>` |

### 3.7 Pelias faults that pelias-rust can correct

- Relation point: `break` on the first missing way, no multipolygon centroid.
- Zip from the alphabetical tag order.
- OA: no license, GeoJSON `id` lost, no unit, no deduplication. The hash of one row is different in CSV and in GeoJSON.
- WOF: parent missed across files, only the first hierarchy, alias filter by substring.
- Street gids not stable, no merge of road segments.
- The admin polygons load again for each importer.
- `dictionary.js:55`: a `replace` without a replacement value, so the `minLength` check does nothing.

## 4. Services that the API calls

### 4.1 Parser (`parser/`, MIT, about 4.8k lines of JS)

`api` loads the parser as a library, not over HTTP (`api/sanitizer/_text_pelias_parser.js`). It keeps only the first solution and texts up to 140 chars. After the parse, `api` builds a char mask and derives `subject` and `admin`. This post-processing must be ported too.

```mermaid
---
config:
  layout: elk
---
flowchart LR
    text[Text] --> tok[Tokenizer: sections, words, phrases 1-10]
    tok --> cls[Classifiers]
    cls --> solve[Cartesian solver]
    solve --> filt[Filters and penalties]
    filt --> best["solution[0]"]
    best --> mask[api: mask, subject, admin]
```

- Tokenizer: sections split on `\n`, `\t`, `,` and quotes. Words split on whitespace, `-`, `/`. Phrases of 1 to 10 words never cross a comma.
- Classifiers (`parser/AddressParser.js:44-86`): `HouseNumber Postcode StreetPrefix StreetSuffix RoadType Directional Ordinal StopWord Intersection Person Chain Place WhosOnFirst` and 6 composite schemes. Postcode uses the chromium-i18n regexes of 15 countries.
- Public labels: housenumber, street, postcode, venue, locality, region, country, dependency, unit, unit_type. The unit classifiers are not connected in this version.
- Solver: cartesian product of the labels without overlap (8 pairs per label, 50000 solutions maximum). Then 10 filters and penalties run. The house number position penalty is 0.05 (0.025 for es and fr). The postcode position penalty is 0.1.
- Score: `(Σ conf·len / Σ len) × (Σ len / coverage) × (1 − penalty)`. On a tie: locality, then region, then country.
- Data: about 9.5 MB of dictionaries. libpostal dictionaries (MIT, 4.1 MB). WOF name lists (3.9 MB, CC-BY, license not written in the repository). chromium-i18n address JSON (1.1 MB, license not written).
- Port estimate: 2 to 3 weeks. Use `indexmap`, because the result depends on the insertion order of the JS objects. The JS test fixtures become the golden tests.

### 4.2 Placeholder (`placeholder/`, MIT, about 2.8k lines)

- One SQLite file (about 350 MB): `docs` (JSON per WOF record), `rtree`, `lineage(id, pid)`, `tokens`, FTS5 `fulltext` with one term per full name.
- Query: windows of 1 to 6 words, longest first. Then a right-to-left reduction: the subject must have the object in its lineage, with the same language or eng/und. Fallback: bbox intersection (0.2°) with a lower rank. Maximum 100 results, sorted by population, then by area.
- `api` uses it for coarse results ("Paris Texas") and to limit a street search to the parent ids.
- **The Admin areas in the Index do not replace it alone.** We lose the lineage join between adjacent words, the bbox fallback, the language rule and the longest-name segmentation. Port: an `fst` map token → ids plus the lineage list, in the Artifact.

### 4.3 Interpolation (`interpolation/`, MIT, about 3.9k lines)

- `street.db` (polylines, names, rtree) and `address.db` (address points projected on the street, parity L/R, plus `VERTEX` rows). Planet: about 176 GB.
- Build: polylines → OA → OSM → TIGER → vertices. A street is "zigzag" (odd on one side, even on the other) or "updown". The vertices get interpolated house numbers.
- House number as a float: each letter adds 0.03. The fraction ½ adds 0.5 and ¾ adds 0.74. A range `a-b` gives its midpoint if a ≥ 10, b ≥ 10 and `1 < b − a ≤ 6`.
- Query: `exact`, else `close`, else `interpolated` on a great circle between two projected points.
- **libpostal `expand_address` runs at build time and at query time** (about 2 GiB of RAM). Without libpostal, the street name match changes.

### 4.4 Admin lookup (`wof-admin-lookup/`, `pip-service/`)

- Layers, from small to large: neighbourhood, borough, locality, localadmin, county, macrocounty, region, macroregion, dependency, country, empire, continent, marinearea, ocean.
- Simplification: tolerance 0.0003°, outer ring only.
- One process per layer, R-tree on the bboxes, then point-in-polygon. The first polygon that contains the point wins.
- **The Hierarchy comes from the WOF metadata, not from a polygon test per layer.** At the first hit in a trusted layer, the Hierarchy = all the ids of `Hierarchy[0]` of the polygon. `neighbourhood` is not trusted: the search continues to the next layer.
- Postal cities: a postcode → city table replaces the borough or the locality. It is used only for USA, ASM, GUM, MNP, PRI, VIR and NLD.
- Memory: 4 to 8 GB for the planet.

## 5. API (`api/`, `query/`, `sorting/`, `labels/`)

### 5.1 Search pipeline (`api/routes/v1.js:214-243`)

```mermaid
---
config:
  layout: elk
---
flowchart TD
    san[Sanitizers] --> lp[libpostal parse]
    lp --> ph1{Admin only?}
    ph1 -- yes --> geo[placeholder: coarse result]
    ph1 -- no --> ph2{Street and admin?}
    ph2 -- yes --> ids[placeholder ids, then ES address_search_using_ids]
    ph2 -- no --> fb[ES FallbackQuery]
    geo --> defer{No result or no address/street/venue?}
    ids --> defer
    fb --> defer
    defer -- yes --> pp[pelias parser, then ES search_pelias_parser]
    defer -- no --> post[Post-processing]
    pp --> post
```

- **The search calls libpostal first.** The pelias parser is the second chance, not the first.
- Post-processing, in order: `trimByGranularity distance confidenceScore confidenceScoreFallback interpolate sortResponseData applyOverrides dedupe accuracy localNamingConventions mapFields parseBBox normalizeParentIds changeLanguage assignLabels geocodeJSON`. `sortResponseData` runs only without venue, address and street results. `changeLanguage` calls placeholder `findbyid`.
- An error does not stop the pipeline. HTTP status: parameter error 400, timeout or ES connection error 502, other 500. An unknown parameter gives the warning `Invalid Parameter: <p>`.
- Autocomplete: pelias parser only (no libpostal), no trim, no sort, **no `confidence`** in the features.
- Reverse: ES with the filters only and a sort by plane distance. Default layers venue, address, street. Radius in [0.00001, 5] km, default 1 km. Coarse reverse goes to pip-service.
- Place: `ids=source:layer:id,…`, ES mget on the gid.

### 5.2 Parameters

| Parameter | Rule |
|---|---|
| `size` | 1 to 40, default 10. ES gets `max(20, 2 × size)` |
| `layers`, `sources` | comma list, `-x` = exclusion, aliases `osm`, `oa`, `gn`, `wof`, `coarse` |
| `text` | NFKC, control chars and quotes removed, truncated to 140 graphemes |
| `focus.point.*`, `boundary.rect.*`, `boundary.circle.*` | complete groups, ranges checked |
| `boundary.country` | ISO2 or ISO3, converted to ISO3 |
| `boundary.gid` | `source:layer:id`, only the id is used |
| `lang` | query string, then `Accept-Language`, default `en` |

The error and warning texts are in the sanitizers (`api/sanitizer/*.js`). The acceptance tests compare some of them.

### 5.3 Queries

| Query | Shape | Main constants |
|---|---|---|
| FallbackQuery (`query/layout/FallbackQuery.js`) | one named `should` clause per layer (`fallback.venue`, `fallback.address`, …) with a `layer` filter | address boost 10. Street boost 5. Focus: exp, scale 50 km, decay 0.5, weight 3. Popularity weight 1, population weight 2. `log1p` = log10(1 + x). Max boost 20, score mode avg, boost mode multiply. |
| search_pelias_parser | must: match `phrase.default` with `minimum_should_match 1<-1 3<-25%`. should: phrase slop 2, focus, popularity, population, number boost 2, street boost 5, zip boost 20, admin `best_fields` | same function scores |
| autocomplete | must: phrase of the complete tokens (slop 3), `constant_score` on the n-grams of the last token (boost 100), admin `cross_fields` | focus weight 15, population weight 3, zip boost 2000. Distance filter by name length: 1 char → 100 km … 8 chars → 2000 km |
| reverse | filters only, sort by `_geo_distance` plane | — |

**trimByGranularity needs the named clauses.** If all the hits come from `fallback.*` clauses, the API keeps only the hits of the most precise layer. The order is `venue address street neighbourhood borough postalcode locality localadmin county macrocounty region macroregion dependency country`.

### 5.4 Post-processing

- confidenceScoreFallback gives 1.0 to an exact match. A fallback gets a value per layer:

| Layer of the result | Confidence |
|---|---|
| venue, address, street, postalcode | 0.8 |
| locality, localadmin, borough, neighbourhood | 0.6 |
| county, macrocounty | 0.4 |
| region | 0.3 |
| other | 0.1 |

- **confidenceScoreFallback always replaces confidenceScore.** It reads `res.meta.queryType` instead of `query_type` (`confidenceScoreFallback.js:29`).
- confidenceScoreReverse: < 1 m → 1.0, < 10 m → 0.9, < 100 m → 0.8, < 250 m → 0.7, < 1 km → 0.6, else 0.5.
- dedupe: O(n²) on the results. `isDifferent` compares the layer, the parent ids, the normalized names and the address. `isPreferred` compares the zip, the canonical source, the layer order and the source order (oa > osm > wof > gn).
- sortResponseData (`sorting/`): mega locality (≥ 4M), country, dependency by population. Large and medium localities by focus distance. Venues by score. The comparator is not transitive.
- localNamingConventions: `"<num> <street>"` becomes `"<street> <num>"` in about 40 countries (DEU, FRA is not in the list, ESP, ITA, NLD, …).
- Labels (`labels/`): one schema per country (default, GBR, USA, AUS, ITA, CAN, FRA, MCO, SGP, KOR, JPN), separator `", "`.

### 5.5 Elasticsearch features without a tantivy equivalent

- Named queries (`_matched_queries`).
- `multi_match` `cross_fields` (term-centric IDF across fields) and `best_fields`.
- `minimum_should_match 1<-1 3<-25%`.
- `function_score` (avg, first, replace, multiply, max_boost, `field_value_factor` log1p, geo decay exp/linear).
- Search analyzer different from the index analyzer per field, and analyzer change in the query.
- `geo_distance`, `geo_bounding_box`, sort by `_geo_distance`.

## 6. Consequences for pelias-rust

| Pelias part | Consequence |
|---|---|
| Synonyms only at index time | The query analyzer stays simple. Copy the synonym files and the multiplexer filter. |
| Parser in the API process | One port in a crate `parser`, with its dictionaries in the Artifact or in the binary. |
| Placeholder | A port is necessary (lineage join). The Admin areas in the Index are not enough. |
| Interpolation | Needs libpostal. Choose: libpostal at build time only, or a simpler street normalizer. |
| Admin lookup | `Hierarchy[0]` semantics and untrusted neighbourhood, in the `admin` crate. |
| Importers | Gid rules of §3.6. Keep the stable gids. Correct the faults of §3.7. |
| libpostal first in search | pelias-rust has no libpostal at query time. The search result can be different from the Oracle. Measure it with the acceptance tests. |
| Named queries | One sub-query per `fallback.<layer>` clause, then the trim on the sub-query results. |
| `function_score` | Our own score in a tantivy collector, with the Pelias constants. |
| Faults kept for parity | `confidenceScoreFallback` always active. Keep the output the same first, then correct it in a separate version. |

## 7. Disk use of Pelias

Field report of the user: one Pelias service filled the disk, and then the other services failed. The code shows these temporary files that no step deletes:

| Component | Temporary files | Code |
|---|---|---|
| OSM importer, pbf2json | LevelDB node store at `imports.openstreetmap.leveldbpath`, tens of GB for the planet | `openstreetmap/stream/pbf.js:39-42`, `pbf2json/cache.go` |
| interpolation, OSM conflation | a second LevelDB node store in `$BUILDDIR/tmp/leveldb` | `interpolation/script/conflate_osm.sh:28-32, 61` |
| interpolation, all conflations | SQLite temporary files in `$BUILDDIR/tmp` | `interpolation/script/conflate_oa.sh:26-30` |
| interpolation, result | `street.db` and `address.db`, about 176 GB for the planet | `docker/README.md` |

The scripts create these folders, but they do not delete them after the run. The planet project puts the data in `/tmp/pelias/data` (`docker/projects/planet/.env:2`).

Probable effect on the other services: Elasticsearch blocks the writes when the disk is full. With the default watermarks, it stops new shards at 85 % and 90 % of disk use, and it sets the indices to read-only at 95 %. This value comes from the Elasticsearch documentation, not from the Pelias code.

Confirmation of the user (2026-12-03): the service that filled the disk in production was `interpolation`.
