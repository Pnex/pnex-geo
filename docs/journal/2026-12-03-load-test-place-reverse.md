# Load test of /v1/place and /v1/reverse: Belgium

Date: 2026-12-03.

## Summary

This record compares the throughput and the latency of `/v1/place` and `/v1/reverse` in pelias-rust and in the Oracle. The data is the full Belgium Index, with one segment per Partition. The load tool, the two servers and Elasticsearch execute on the same machine, so the results are for information only. The reference measurement will execute on a dedicated VM.

## Method

- Machine: laptop, 16 threads, 62 GiB of memory. The machine was not idle.
- Requests: 5,000 random Places of the Oracle Elasticsearch (`tools/load/urls.py`, seed 3). `/v1/place` asks for the gid of the Place. `/v1/reverse` asks for a point at 500 m or less from the Place.
- Load: `k6` with 16 virtual users for 30 s per route and per server (`tools/load/k6.js`).
- pelias-rust: the example `serve` of the crate `server`, on `idx-full`. The Oracle: the `pelias/api:master` container with Elasticsearch 8.19.25, `pip-service` and `placeholder`.

## Results

| Route | Server | Requests per second | p50 | p95 | p99 |
|---|---|---|---|---|---|
| `/v1/place` | pelias-rust | 37,972 | 0.27 ms | 0.95 ms | 2.19 ms |
| `/v1/place` | Oracle | 1,578 | 8.76 ms | 14.46 ms | 32.74 ms |
| `/v1/reverse` | pelias-rust | 1,950 | 7.38 ms | 13.25 ms | 18.71 ms |
| `/v1/reverse` | Oracle | 221 | 68.7 ms | 113.0 ms | 163.8 ms |

All the requests gave the status 200.

Memory after the load:

| Server | Memory |
|---|---|
| pelias-rust, one process | 1,881 MiB RSS. The RSS includes the pages of the Index files that the process read. |
| Oracle, six containers | 4,614 MiB: Elasticsearch 3,106 MiB, `placeholder` 690 MiB, `api` 289 MiB, `libpostal` 192 MiB, `interpolation` 182 MiB, `pip-service` 155 MiB |

## Index build with one segment

`index_places` now merges each Partition into one segment after the last commit.

| Step | Time | Peak memory | CPU | Output |
|---|---|---|---|---|
| `index_places`, two Partitions at the same time, `cell` field, one segment | 258 s | 5.2 GiB | 422 % | 3.6 GiB |

With one segment, `compare_reverse` gives 2.7 ms per reverse query on average, against 3.9 ms with 25 segments. Elasticsearch gives 5.5 ms (`took`).
