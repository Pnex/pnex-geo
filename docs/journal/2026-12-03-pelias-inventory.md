# 2026-12-03: inventory of the Pelias repositories

Source: `gh repo list pelias` on 2026-12-03. The GitHub organisation has 63 repositories. This list gives the repositories that a Pelias install uses, with their language and the last push date.

| Repository | Language | Last push | Role |
|---|---|---|---|
| `api` | JavaScript | 2026-11-30 | HTTP API |
| `query` | JavaScript | 2026-09-18 | Elasticsearch queries |
| `sorting`, `labels` | JavaScript | 2026-09-18 | result order, labels |
| `schema` | JavaScript | 2026-11-25 | Elasticsearch mappings |
| `dbclient` | JavaScript | 2026-09-24 | bulk write to Elasticsearch |
| `docker-elasticsearch`, `packer-elasticsearch`, `terraform-elasticsearch` | Shell, HCL | 2026-11-30 | Elasticsearch deployment |
| `parser` | JavaScript | 2026-09-18 | query parser |
| `libpostal-service` | Dockerfile (Go + C) | 2026-07-08 | libpostal parser |
| `placeholder` | JavaScript | 2026-10-21 | coarse geocoder (SQLite) |
| `pip-service`, `wof-admin-lookup`, `polygon-lookup` | JavaScript | 2026-09-22 | point-in-polygon |
| `spatial` | JavaScript | 2026-10-21 | SpatiaLite service, not finished |
| `interpolation` | JavaScript | 2026-11-27 | address interpolation (SQLite) |
| `whosonfirst`, `wof` | JavaScript | 2026-09-28 | WOF importer |
| `openstreetmap`, `pbf2json` | JavaScript, Go | 2026-11-27 | OSM importer |
| `openaddresses` | JavaScript | 2026-09-26 | OA importer |
| `geonames`, `polylines`, `csv-importer`, `transit` | JavaScript | 2026-10-21 | other importers |
| `blacklist-stream`, `postal-cities` | JavaScript | 2026-09-21 | filters, postcode data |
| `model`, `config`, `logger`, `microservice-wrapper` | JavaScript | 2026-11-26 | shared code |
| `docker` | Shell | 2026-11-26 | compose of all the services |
| `acceptance-tests`, `fuzzy-tester`, `fuzzy-tests`, `compare` | JavaScript, Vue | 2026-11-29 | tests and comparison |

## Other projects

- `ellenhp/airmail` is a geocoder in Rust with tantivy (Apache-2.0). Its last push is from 2025-08-08. It is a source of ideas only: see `2026-12-03-pelias-analysis.md` §2.
