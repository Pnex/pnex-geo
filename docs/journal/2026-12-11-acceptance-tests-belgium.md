# Acceptance tests on Belgium (2026-12-11)

## Summary

We executed the `pelias/acceptance-tests` (commit `5b11c3b`, 847 tests) against the Oracle (:4000) and PNeX Pelias (:4001). Both serve the Belgium data. Most tests are for other countries, so this test set does not measure the quality on Belgium. It found one crash in PNeX Pelias and one fault in the Oracle setup.

## Procedure

1. Install `pelias-fuzzy-tester` 1.19 in the clone (`npm install --omit=dev --ignore-scripts`).
2. Write a `pelias.json` with `acceptance-tests.endpoints` for the two servers.
3. Execute `fuzzy-tester -e <endpoint> -m 4` for each server.
4. Compare the status of each test, line by line.

## Results

| Measure | Oracle | PNeX Pelias |
|---|---|---|
| Pass | 6 | 3 |
| Expected failures | 126 | 126 |
| Success rate | 15.58 % | 15.23 % |
| Tests with a result | 283 | 114 |
| Tests with an unexpected status code | 26 | 26 |

| Oracle | PNeX Pelias | Tests |
|---|---|---|
| no result | no result | 535 |
| result, fail | no result | 169 |
| result, fail | result, fail | 108 |
| status code | status code | 26 |
| pass | no result | 3 |
| pass | pass | 3 |
| no result | result, fail | 3 |

- The 3 extra passes of the Oracle are tests with only an `unexpected` condition. Any result that is not the `unexpected` Place passes. They are not better results.
- The 169 tests where only the Oracle gives a result are queries for other countries. The Oracle gives a Belgian Place that matches part of the text: "rigaer strasse 11, berlin" gives "Limburger Straße 11, Welkenraedt". The cause is the Fallback query of Pelias, which does not require all the words. PNeX Pelias requires all the words of the name or the street.

## Faults found

- **PNeX Pelias crash.** A phrase of synonyms at one position (Admin analyzer, "dr" gives "doktor" and "dr") made a `PhraseQuery` with one term. tantivy panics on it, and the connection closed. Fix: commit `ce5a075`. A panic in a route now gives `500`.
- **Oracle setup.** The API container started before Elasticsearch on 2026-12-04. Thus `type_mapping_discovery` failed, and the Oracle used the default source and layer lists (`borough`, `geonames`). We restarted `pelias_api`. After the restart, the `400` responses are the same on the two servers. **Caution:** start `pelias_api` after Elasticsearch is ready, or the sanitizers of the Oracle accept other layers and sources.

## Conclusion

The `acceptance-tests` cannot be the exit test of P2 on Belgium: only 6 tests pass on the Oracle. A Belgium test set with real queries is necessary (`run.md` §7).
