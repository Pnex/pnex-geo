# Load test of all the routes: Belgium

Date: 2026-12-11.

## Summary

This record compares the throughput and the latency of PNeX Pelias and the Oracle on the five main routes: `/v1/search`, `/v1/autocomplete`, `/v1/search/structured`, `/v1/place` and `/v1/reverse`. The data is the full Belgium Index on the local disk, without the Cache. The load tool, the two servers and Elasticsearch execute on the same machine, so the results are for information only. The P2 exit test needs the same measure in each Cache mode, on a dedicated VM.

## Method

- Machine: laptop, 16 threads, 62 GiB of memory. The machine was not idle.
- Requests: 5,000 random Places of the Oracle Elasticsearch (`tools/load/urls.py`, seed 3). The texts have the same forms as `tools/compare_text.py`:
  - `/v1/search`: the name and the locality.
  - `/v1/autocomplete`: the name, cut at 40 % to 90 % of its length.
  - `/v1/search/structured`: the address and the locality, 4,884 Places with a street.
  - `/v1/place`: the gid. `/v1/reverse`: a point at 500 m or less from the Place.
- Load: `k6` with 16 virtual users for 30 s per route and per server (`tools/load/k6.js`).
- PNeX Pelias: the example `serve` of the crate `server` at commit `cc3ae57`, with libpostal, Placeholder and `DEFAULT_PARAMETERS` of the Oracle. The Index has the languages `default` and `en`, one segment per Partition.
- The Oracle: the `pelias/api:master` container with Elasticsearch 8.19.25, `libpostal`, `pip-service`, `placeholder` and `interpolation`.

## Results

| Route | Server | Requests per second | p50 | p95 | p99 | max |
|---|---|---|---|---|---|---|
| `/v1/search` | PNeX Pelias | 886 | 13.4 ms | 43.5 ms | 104.9 ms | 355 ms |
| `/v1/search` | Oracle | 79 | 125.8 ms | 668.9 ms | 991.2 ms | 2,492 ms |
| `/v1/autocomplete` | PNeX Pelias | 1,130 | 9.1 ms | 33.6 ms | 110.4 ms | 804 ms |
| `/v1/autocomplete` | Oracle | 191 | 73.0 ms | 150.5 ms | 360.9 ms | 769 ms |
| `/v1/search/structured` | PNeX Pelias | 1,432 | 8.9 ms | 18.9 ms | 44.1 ms | 328 ms |
| `/v1/search/structured` | Oracle | 183 | 62.2 ms | 265.7 ms | 529.6 ms | 791 ms |
| `/v1/place` | PNeX Pelias | 24,303 | 0.5 ms | 1.4 ms | 2.5 ms | 115 ms |
| `/v1/place` | Oracle | 1,000 | 12.4 ms | 19.8 ms | 54.8 ms | 1,374 ms |
| `/v1/reverse` | PNeX Pelias | 1,114 | 12.2 ms | 26.5 ms | 40.9 ms | 668 ms |
| `/v1/reverse` | Oracle | 145 | 100.8 ms | 194.1 ms | 301.6 ms | 578 ms |

All the requests gave the status 200.

The throughput of PNeX Pelias is 6 to 24 times the throughput of the Oracle. Its p95 is 5 to 15 times lower.

Memory after the load:

| Server | Memory |
|---|---|
| PNeX Pelias, one process | 3,978 MiB RSS. The RSS includes the libpostal model and the pages of the Index files that the process read. |
| Oracle, six containers | 4,667 MiB: Elasticsearch 3,028 MiB, `placeholder` 752 MiB, `libpostal` 506 MiB, `api` 256 MiB, `pip-service` 127 MiB, `interpolation` 70 MiB |

## Notes

- The `/v1/reverse` throughput of PNeX Pelias is lower than on 2026-12-03 (1,950 requests per second). The machine was not idle, and the Index now has the `en` fields and the patched field length. Measure again on the VM.
- The p99 of `/v1/search` and `/v1/autocomplete` comes from the texts with a very frequent word (`rue`, `de`). There, a `minimum_should_match` of one clause scores the full union of the postings. A block-max pruning of these unions can reduce it.
