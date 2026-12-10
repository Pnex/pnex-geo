<p align="center">
  <a href="https://pnex.io">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://pnex.io/logo-light.png">
      <img src="https://pnex.io/logo.png" alt="PNeX" width="200">
    </picture>
  </a>
</p>

<h1 align="center">PNeX Geo</h1>

<h3 align="center">Your addresses and your routes. Your server. One binary.</h3>

<p align="center">
  Two open-source products of <a href="https://pnex.io">PNeX</a>, from one repository.<br>
  Each one is one process and one file on S3.
</p>

<p align="center">
  <a href="https://www.rust-lang.org"><img alt="Rust" src="https://img.shields.io/badge/rust-2024-orange?logo=rust"></a>
  <a href="#status"><img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-yellow"></a>
  <a href="#products"><img alt="APIs: Pelias and Valhalla" src="https://img.shields.io/badge/API-Pelias%20%7C%20Valhalla-blue"></a>
</p>

<p align="center">
  <a href="https://pnex.io"><b>PNeX</b></a> ·
  <a href="docs/architecture/overview.md"><b>Docs</b></a> ·
  <a href="docs/architecture/roadmap.md"><b>Roadmap</b></a> ·
  <a href="docs/journal/"><b>Results</b></a>
</p>

---

> [!WARNING]
> **In development.** The numbers below are early. We took them on a laptop, with the Belgium data. The load tool and both servers shared the machine. The reference test will use a dedicated VM. The first results are very good.

## Products

| Product | What it does | API | Status |
|---|---|---|---|
| [**PNeX Pelias**](#pnex-pelias) | Finds addresses and places (geocoder) | [Pelias](https://github.com/pelias) `/v1/*` | in development |
| [**PNeX Valhalla**](#pnex-valhalla) | Calculates routes, matrices and isochrones | [Valhalla](https://github.com/valhalla/valhalla) | design |

Both products share the storage on S3, the weekly Build and the deployment. Each product has its own file on S3 and its own server.

## PNeX Pelias

<p align="center">
  <img src="assets/logo.svg" width="88" alt="PNeX Pelias logo">
</p>

PNeX Pelias is a new geocoder. One process and one file on S3. No Elasticsearch. It reads open data and finds addresses and places. It keeps the HTTP API of [Pelias](https://github.com/pelias), so the clients of Pelias still work.

- **Build**: each week, `task build` reads OpenStreetMap, OpenAddresses and Who's On First. It writes one Artifact for S3 and a torrent.
- **Run**: `geo run` serves the API from that Artifact. One process does the work of the Pelias services and of Elasticsearch.

PNeX Pelias is part of the PNeX vision. Your sources, your server, your data: a team can host it alone, on a small machine, from open data.

### Status

#### Speed and memory (Belgium)

| | Pelias | PNeX Pelias | Gain |
|---|---|---|---|
| Open data → searchable index | 36 min 22 s | 6 min 48 s (ingest 150 s + index 258 s) | ×5.3 |
| `/v1/place` under load (16 users) | 1,578 req/s, p95 14.5 ms | 37,972 req/s, p95 0.95 ms | ×24 |
| `/v1/reverse` under load (16 users) | 221 req/s, p95 113 ms | 1,950 req/s, p95 13.3 ms | ×8.8 |
| Memory at idle | 4.4 GiB (6 containers) | 46 MiB (1 process) | ×95 less |
| Memory under load | 4.6 GiB | 1.9 GiB, mostly index pages in the OS cache | ×2.4 less |
| Index size | 3.0 GiB (Elasticsearch) | 3.6 GiB (tantivy) | — |
| Server start | — | 0.9 s | — |

#### Parity with Pelias

We compare each route with a running Pelias on the same data. The goal is the same response, field by field.

| Part | Result |
|---|---|
| Text analyzers | all golden texts are the same |
| Admin lookup (the parents of each place) | 20,000 / 20,000 the same |
| `/v1/place` | 4,256 / 4,256 Features the same |
| `/v1/reverse` | 226 / 276 responses the same, 238 if we ignore the order of ties. All 65 coarse requests are the same. |
| `/v1/search` sanitizers | 57 / 60 the same |

The other `/v1/reverse` responses differ only on ties. Two places are at the same distance, and Elasticsearch orders them by an internal number.

The details are in [`docs/journal/`](docs/journal/).

#### What works today

- `/v1/place` and `/v1/reverse`, with the coarse reverse, `lang` and `Accept-Language`.
- The Build of Belgium: ingest of all the sources, then the index.

- A web Dashboard at `/ui`, in French and English, with a light and a dark theme. It puts together the Pelias tools: a search page with a map, a page that compares two servers and the API reference. See [`docs/architecture/ui.md`](docs/architecture/ui.md).
- An OpenAPI 3.1 document at `/v1/openapi.json`. The Dashboard shows it and gives its download.

#### The Dashboard

A reverse request on the Grand-Place of Brussels. A click on the map sends a new request for that point.

<p align="center"><img src="assets/ui-search.jpg" alt="The Search page: a reverse request on the Grand-Place of Brussels, with the results on a light map" width="800"></p>

<p align="center"><img src="assets/ui-search-dark.jpg" alt="The same Search page with the dark theme" width="800"></p>

The same request to PNeX Pelias and to Pelias, side by side:

<p align="center"><img src="assets/ui-compare.jpg" alt="The Compare page: PNeX Pelias at the left, Pelias at the right, the same Features" width="800"></p>

The API page shows each route and gives the JSON file:

<p align="center"><img src="assets/ui-api.jpg" alt="The API page: the routes /v1/place and /v1/reverse with their parameters, and the download button" width="800"></p>

Not yet: `/v1/search`, `/v1/autocomplete` and `/v1/search/structured`. They need the address parser. See the [roadmap](docs/architecture/roadmap.md).

## PNeX Valhalla

PNeX Valhalla is a routing service with the Valhalla API. The binary links the Valhalla library. The server downloads one file from S3 to a temporary volume, then serves `/route`, `/sources_to_targets`, `/isochrone` and the map matching routes. It needs no other service and no database.

Status: design. See [`docs/architecture/routing.md`](docs/architecture/routing.md).

## Documentation

Start with [`docs/architecture/overview.md`](docs/architecture/overview.md). Then read [`docs/architecture/roadmap.md`](docs/architecture/roadmap.md).

## License

The code of pnex-geo is under the MIT license or the Apache License 2.0, at your choice. See [`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE). Unless you state otherwise, a contribution that you submit has the same two licenses.

## Credits

PNeX Pelias ports the logic of the Pelias project (MIT). It is not part of the Pelias project, and Pelias does not endorse it. PNeX Valhalla links the Valhalla library (MIT). It is not part of the Valhalla project, and Valhalla does not endorse it. The licenses of the code that we port or ship are in [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). Each data source keeps its license. See [`docs/journal/2026-12-03-sources-and-licenses.md`](docs/journal/2026-12-03-sources-and-licenses.md).
