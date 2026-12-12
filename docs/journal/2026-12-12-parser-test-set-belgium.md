# Address parser: test set of Belgium and score of libpostal (2026-12-12)

## Summary

The test set has 13,358 Belgian addresses with known answers. libpostal gives all the fields correct for 93.9 % of them. This is the target of the new parser (`run.md` D53).

## Test set

- Source: the OA files of BOSA (`be/bru`, `be/vlg`, `be/wal`). Each feature gives `street`, `number`, `unit`, `postcode` and `city`, the municipality.
- Sample: 1 feature in 600, with a stable hash of the file and the `id`. One text per address. Duplicates of street, number, postcode and unit are removed.
- Regions: Flanders 7,082, Wallonia 3,528, Brussels 2,748 (French and Dutch).
- Formats: 9 usual forms of a Belgian address, one per text. A box number gets `bus` (Dutch) or `bte` (French) before it. Other units, for example floors, are not used.
- Score: a text is exact when each expected field is correct and no other field occurs. Case and punctuation do not count.
- Tool: `cargo run --release -p postal --example eval -- make <OA folder> 600`, then `-- score <file>`.

## Score of libpostal

| Format | Texts | Exact | road | house_number | postcode | city | unit |
|---|---|---|---|---|---|---|---|
| `{n} {s}, {z} {c}` | 1816 | 93.4 % | 94.8 % | 94.5 % | 95.5 % | 96.0 % | — |
| `{s} {n}` | 1824 | 99.5 % | 99.5 % | 99.6 % | — | — | — |
| `{s} {n} {u}` | 364 | 99.2 % | 99.5 % | 99.5 % | — | — | 99.7 % |
| `{s} {n} {u}, {z} {c}` | 380 | 97.6 % | 97.9 % | 97.9 % | 98.4 % | 98.4 % | 99.7 % |
| `{s} {n} {z} {c}` | 1821 | 97.1 % | 99.1 % | 99.7 % | 99.8 % | 97.5 % | — |
| `{s} {n}, {c}` | 1775 | 96.6 % | 97.1 % | 99.5 % | — | 97.2 % | — |
| `{s} {n}, {z} {c}` | 1886 | 97.3 % | 99.3 % | 99.7 % | 99.9 % | 97.9 % | — |
| `{s}, {z} {c}` | 1814 | 94.0 % | 96.1 % | — | 95.1 % | 96.5 % | — |
| `{z} {c}, {s} {n}` | 1678 | 76.2 % | 76.7 % | 95.5 % | 95.9 % | 77.1 % | — |
| all | 13358 | 93.9 % | 95.1 % | 98.2 % | 97.3 % | 94.1 % | 99.7 % |

## Errors of libpostal

- Postcode and city first: libpostal joins the city and the street, for example `jemeppe ruelle au loup`.
- A street name without a usual street word becomes `house`: `Cité Modèle`, `Sas`, `Galerie de Waterloo`.
- A Brussels municipality after the street without a postcode becomes a second road: `Avenue Molière 93, Forest`.
- A Dutch street name that starts with `de` and comes after the number keeps the number: `6 de Berlaimontlaan`.

## Limits

- The texts come from templates, not from real queries. Real queries have more errors and abbreviations.
- Brussels has more addresses than its share, because BOSA gives one feature per box number.
