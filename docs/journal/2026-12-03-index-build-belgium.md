# Index build and /v1/place parity: Belgium

Date: 2026-12-03.

## Summary

This record gives the time and the size of the first full Index of Belgium, and the `/v1/place` parity on it. The machine and the data are the same as in `2026-12-03-ingest-benchmark-belgium.md`. The machine was not idle. Thus the times are for information only, and the reference measurement will execute on a dedicated VM.

## Results

| Step | Time | Peak memory | CPU | Output |
|---|---|---|---|---|
| `ingest_all` (all the Sources, Places table zstd 19) | 150 s | 10.2 GiB | 765 % | 288 MiB |
| `index_places`, Partition `odbl` (4,761,300 Places) | 97 s | | | 1,289 MiB |
| `index_places`, Partition `open` (8,002,060 Places) | 144 s | | | 2,311 MiB |
| `index_places`, total | 242 s | 2.4 GiB | 354 % | 3.6 GiB |
| Oracle Elasticsearch index `pelias` (12,763,360 documents) | in the 36 min 22 s of the Pelias import | | | 3.0 GiB |

`index_places` built the two Partitions one after the other. After commit `18d8b9a`, it builds them at the same time:

| Step | Time | Peak memory | CPU |
|---|---|---|---|
| `index_places`, two Partitions at the same time | 180 s | 3.4 GiB | 578 % |
| `index_places`, two Partitions at the same time, with the `cell` field (D7) | 209 s | 3.8 GiB | 526 % |

With the `cell` field, the Index takes 3.7 GiB.

## Parity

| Check | Result |
|---|---|
| Admin lookup, `compare_admin` on the dump sample | 20,000 of 20,000 documents have the same `parent` |
| `/v1/place`, `compare_place`, one Place in 3,000 of each Partition | 4,256 of 4,256 Features are the same as the Oracle, `label` and `changeLanguage` included |
