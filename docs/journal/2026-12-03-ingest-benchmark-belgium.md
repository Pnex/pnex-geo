# Ingest benchmark: Belgium, Pelias and pelias-rust

Date: 2026-12-03.

## Summary

This record compares the time of the Pelias importers with the time of `ingest` on the same Belgian data, on the same machine. The two give the same Places per Source (see the parity results below). The Pelias time includes the Elasticsearch indexing. The `ingest` time includes the Places table in GeoParquet. Thus the two numbers measure the same work up to the output format, not the same output.

## Conditions

| Item | Value |
|---|---|
| Machine | Intel Core Ultra 7 255H laptop, 16 CPUs, 62 GiB RAM, NVMe disk |
| Power | platform profile `low-power`, governor `powersave`, cores at 0.8 to 2.3 GHz |
| Other load | `tracker-miner`, `rustfs`, a browser and `rust-analyzer` used about 3 cores. The swap was full. |
| Pelias | `pelias/docker`, project `belgium`, log `projects/belgium/oracle.log` |
| pelias-rust | `rustc 1.99.0`, `--release`, example `ingest_all` |
| OSM | `belgium-latest.osm.pbf`, 668 MiB |
| OA | 4 BOSA files, 2.3 GiB of GeoJSON lines |
| WOF | `whosonfirst-data-admin-be-latest.db`, `whosonfirst-data-postalcode-be-latest.db` |

## Results

| Step | Pelias | pelias-rust |
|---|---|---|
| Polyline extract (`pbf streets`) | about 1 min | 8 s |
| OA import | 21 min 42 s (1302 s, importer log) | see the total |
| WOF, OSM, polylines and CSV import | 14 min 40 s | see the total |
| All the imports, Sources only | 36 min 22 s, with Elasticsearch indexing | 96 s, no output |
| All the imports, with output | 36 min 22 s | 236 s, Places table zstd 19 (289 MiB) |

In pelias-rust, OA (Partition `open`) and OSM (Partition `odbl`) execute at the same time. Each Source uses all the cores. Thus the time per Source does not add up to the total.

Peak memory of pelias-rust: 10.7 GiB. The OSM Node cache is in memory (`ingestion.md` §7).

Progression of pelias-rust in this session, for the same output:

| Version | Total | CPU |
|---|---|---|
| One core, zstd 9 | 637 s | 100 % |
| Parallel Sources, zstd 9 | 247 s | 414 % |
| Parallel Sources, zstd 19, OA and OSM at the same time | 236 s | 783 % |

## Parity

| Source | Places | Same as the Oracle |
|---|---|---|
| WOF | 13,140 | 13,140 of 13,140 documents |
| OA | 7,988,920 | same count. 10,000 sample documents are the same, except 32 `neighbourhood` parents |
| OSM venues and addresses | 401,232 and 4,216,196 | same counts. 9,698 of 9,709 sample documents are the same, the other 11 are `neighbourhood` overlaps |
| OSM streets | 143,872 | the polyline file is the same byte for byte. 291 of 291 sample documents are the same |

## Limits of the comparison

- The machine was not idle and was in low-power mode. The same pelias-rust step gave 236 s to 286 s in different executions. Thus the pelias-rust times are pessimistic. The reference measurement will execute on a dedicated VM. The power mode of the Pelias import is not known.
- Pelias writes into Elasticsearch, and pelias-rust writes a GeoParquet file. The Index of pelias-rust (P2) does not exist yet. Compare the time from the Sources to a searchable Index when P2 is done.
- Pelias also prepares `placeholder` and `interpolation` (19 min 05 s for `pelias prepare all`, with the polyline extract). pelias-rust does not port them yet.
- The zstd 19 compression takes about 140 s of the 236 s. Without the output, the Sources take 96 s.
