# libpostal port: parity, memory and latency (2026-12-12)

## Summary

The Rust port of the libpostal parser (`run.md` D52) gives the same result as the C library on 13,444 texts. It uses 20 MiB of RAM in place of 1.9 GiB. Its latency is the same as the latency of the C library.

## Setup

- Machine: laptop, 16 threads, 62 GiB of memory. The machine was not idle.
- Model: the published libpostal model files (`LIBPOSTAL_DATA`).
- C reference: `libpostal.a`, linked with the feature `c-oracle`.
- Texts: `corpus.jsonl` (8,686 texts of the Placeholder corpus), `real.jsonl` (4,718 Belgian addresses) and 40 crafted texts.
- Tool: `cargo run --release -p postal --features c-oracle --example port_parse -- <texts.jsonl>`.

## Results

| Check | Result |
|---|---|
| `parse_address`, labels and values | same on 13,444 of 13,444 texts |
| Features of each token | same on the 9,397 texts that go through the CRF |
| Address dictionary searches | same on 80,096 searches |

| Measure | Port | C library |
|---|---|---|
| Model load | 30 ms | 2.0 s to 6.1 s |
| Anonymous memory after the load | +20 MiB | +1.9 GiB |
| Page cache of the model files | 1.2 GiB, shared, the OS can free it | — |
| Parse, `corpus.jsonl` | 8.7 µs per text | 9.7 µs per text |
| Parse, `real.jsonl` | 20.8 µs per text | 17.6 µs per text |
| Parse, first pass (page faults) | 17 µs to 39 µs per text | — |

The port needs no lock. The C library needs a Mutex: one parse at a time.

## Server (Belgium)

The example `serve` of the crate `server`, with the port:

- The HTTP port opens in 3.3 s. libpostal is ready at the same time.
- Memory at idle: 137 MiB RSS (101 MiB anonymous).
- `Rue de la Loi 16, 1000 Bruxelles` gives the same `parsed_text` as before.
