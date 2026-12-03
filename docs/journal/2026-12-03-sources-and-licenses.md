# 2026-12-03: data sources and licenses

Research for `licensing.md` and `build.md`. All values were read on 2026-12-03. This is not legal advice.

## Data sources

| Source | Where | Size | Last update | License |
|---|---|---|---|---|
| OSM planet | `planet.openstreetmap.org/pbf/planet-latest.osm.pbf` | 89 GB | 2026-11-26 (weekly) | ODbL 1.0 |
| OA global collection | `v2.openaddresses.io/batch-prod/collection-global.zip` (redirect to a signed R2 URL, no login) | 76.8 GB | 2026-11-30 | per source |
| OA one job output | `batch.openaddresses.io/api/job/<id>/output/…` | — | — | HTTP `403` without login |
| WOF SQLite | `data.geocode.earth/wof/dist/sqlite/inventory.json` (478 files, with sha256) | 147 GB total | **2025-10-14** | CC0 + per source |
| WOF git | `github.com/whosonfirst-data/*` (example: `whosonfirst-data-admin-fr`) | — | 2026-10-27 | same |
| Geonames | `download.geonames.org/export/dump/` | — | daily | CC BY 4.0 |
| Overture | GeoParquet, per theme | — | monthly releases | per theme, see below |

The WOF SQLite files are 14 months older than the WOF git repositories.

## OpenAddresses licenses

Count over `sources/**/*.json` of `openaddresses/openaddresses` (2803 address layers):

| `license` field | Layers |
|---|---|
| no license text | 1917 (68 %) |
| `share-alike: true` | 17 |
| `share-alike: false` | 630 |
| `attribution: true` | 884 |

| Most frequent license texts | Layers |
|---|---|
| CC BY 4.0 (all spellings) | ≈ 240 |
| Licence Ouverte Etalab 2.0 (France BAN) | 105 |
| Public Domain | 67 |
| datos.gob.mx | 32 |
| Indemnification | 28 |
| CC0 1.0 | 13 |

The source JSON is CC0. The OA repository code is BSD-3-Clause. OA does not relicense the data: each source keeps its own license.

## OSMF Geocoding Guideline (endorsed 2017-08-24)

- One geocoding result is an insubstantial extract, not a Produced Work.
- A new database that contains the whole or a substantial part of OSM is a Derivative Database. A database "used as a general purpose geodatabase" is a systematic aggregation.
- A geocoder can search an OSM database and a non-OSM database together. The non-OSM database stays outside share-alike.
- An application that uses a geocoder with OSM data must credit OpenStreetMap.

Horizontal Map Layers Guideline (endorsed 2014-06-06): the test is per feature type. If OSM data and non-OSM data are combined for one feature type, share-alike applies to that feature type.

## Overture themes

| Theme | License |
|---|---|
| addresses | per source, all permissive (CC BY 4.0, CC0, OGL, public domain) |
| places | per record: CDLA Permissive 2.0 (Meta), Apache-2.0 (Foursquare), CC0 (AllThePlaces) |
| divisions, base, buildings, transportation | ODbL |

## Software licenses

| Component | License | Use |
|---|---|---|
| `tantivy` 0.27 | MIT | linked |
| `object_store` 0.14 | MIT/Apache-2.0 | linked |
| `foyer` 0.22 | Apache-2.0 | linked |
| `moka` 0.12 | MIT OR Apache-2.0 | linked (fallback) |
| `osmpbf` 0.3 | MIT OR Apache-2.0 | linked |
| `rstar` 0.14, `geo` 0.34 | MIT OR Apache-2.0 | linked |
| `s2` 0.2 | Apache-2.0 | linked |
| `axum` 0.8, `tokio` 1.54 | MIT | linked |
| `rusqlite` 0.43 | MIT | linked (SQLite: public domain) |
| `parquet`, `arrow` 60 | Apache-2.0 | linked |
| `geoparquet` 0.10 | MIT OR Apache-2.0 | linked |
| `zstd` 0.14 | BSD-3-Clause | linked |
| `flatgeobuf` 7.0 | BSD-2-Clause AND (MIT OR Apache-2.0) | linked (admin polygons, D38) |
| `h3o` 0.11 | BSD-3-Clause | candidate |
| `osmpbfreader` 0.19 | WTFPL | rejected (unclear license) |
| `imdl` (intermodal) | CC0-1.0 | external tool |
| `osmium-tool` | GPL-3.0 | external tool |
| Garage | AGPL-3.0 | external service (dev, self-host) |
| RustFS | Apache-2.0 | external service (candidate) |
| MinIO community edition | AGPL-3.0, repository archived 2026-04 | rejected |
| Pelias (`api`, `parser`, `openstreetmap`, …) | MIT | port of code: keep the MIT notice |
| `ellenhp/airmail` | Apache-2.0 | reference: keep the NOTICE if we copy code |
| libpostal | MIT | not used (D9) |

## Links

- https://osmfoundation.org/wiki/Licence/Community_Guidelines/Geocoding_-_Guideline
- https://osmfoundation.org/wiki/Licence/Community_Guidelines/Horizontal_Map_Layers_-_Guideline
- https://github.com/openaddresses/openaddresses
- https://geocode.earth/docs/reference/data_sources/
- https://docs.overturemaps.org/attribution
- https://docs.overturemaps.org/guides/places
- https://geonames.org/export/
- https://planet.openstreetmap.org/pbf/
