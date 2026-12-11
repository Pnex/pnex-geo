#!/usr/bin/env python3
"""Compare the score of the phrase clauses of the Oracle (Elasticsearch) with the score of `index::search::phrase`.

Usage: tools/compare_phrase.py N INDEX_DIR... (for example ../pnex-geo-data/idx/odbl ../pnex-geo-data/idx/open)

It takes N random addresses of the Oracle, sends their text to the Oracle `/v1/search` and `/v1/autocomplete` with
`debug=1`, and keeps each `match_phrase` clause of the Elasticsearch queries. For each clause, Elasticsearch gives
its best 5 documents and their score. The example `compare_phrase` gives our score for the same documents.
"""
import json, os, subprocess, sys, urllib.parse, urllib.request

ES, ORACLE = "http://localhost:9200/pelias", "http://localhost:4000/v1/"
SEARCH_ANALYZER = {"phrase.default": "peliasQuery", "address_parts.street": "peliasQuery", "address_parts.number": "peliasHousenumber",
                   "address_parts.zip": "peliasZip", "address_parts.unit": "peliasUnit", "parent.postalcode": "peliasZip"}


def post(url, body):
    return json.load(urllib.request.urlopen(urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})))


def clauses(node, out):
    if isinstance(node, dict):
        for k, v in node.items():
            if k == "match_phrase":
                (field, p), = v.items()
                p = p if isinstance(p, dict) else {"query": p}
                out.add((field, str(p["query"]), p.get("slop", 0), p.get("analyzer")))
            else:
                clauses(v, out)
    elif isinstance(node, list):
        for v in node:
            clauses(v, out)


def phrase_freq(e):
    """The `freq` of the Lucene explanation, or of ours (`phraseFreq`)."""
    d = e["description"]
    if "phraseFreq=" in d: return float(d.split("phraseFreq=")[1].split()[0].rstrip(")"))
    if d == "phraseFreq": return e["value"]
    if d.startswith("score(freq="): return float(d.split("freq=")[1].split(")")[0])
    for c in e.get("details", []):
        f = phrase_freq(c)
        if f is not None: return f
    return None


def ours(field):
    # The `_a` fields are not in the Index.
    if field.endswith("_a") or field.startswith("name."):
        return None
    return field.replace("address_parts.", "address_").replace(".", "_")


n, dirs = int(sys.argv[1]), sys.argv[2:]
docs = post(ES + "/_search", {"size": n, "query": {"function_score": {"query": {"term": {"layer": "address"}}, "random_score": {"seed": 7, "field": "_seq_no"}}}})
found = set()
for h in docs["hits"]["hits"]:
    a = h["_source"].get("address_parts", {})
    text = f"{a.get('number', '')} {a.get('street', '')}".strip()
    for route, t in (("search", text), ("autocomplete", text), ("autocomplete", text[:-2])):
        d = json.load(urllib.request.urlopen(ORACLE + route + "?" + urllib.parse.urlencode({"text": t, "debug": 1})))
        for step in d["geocoding"].get("debug", []):
            for v in step.values():
                if isinstance(v, dict) and "ES_req" in v:
                    clauses(v["ES_req"]["body"], found)

cases = []
for field, text, slop, analyzer in sorted(found):
    if ours(field) is None or len(text.split()) < 2:
        continue
    mp = {"query": text, "slop": slop}
    if analyzer:
        mp["analyzer"] = analyzer
    r = post(ES + "/_search?search_type=dfs_query_then_fetch", {"size": 5, "query": {"match_phrase": {field: mp}}})
    for h in r["hits"]["hits"]:
        x = post(f"{ES}/_explain/{urllib.parse.quote(h['_id'], safe='')}", {"query": {"match_phrase": {field: mp}}})["explanation"]
        cases.append({"freq": phrase_freq(x), **{"field": ours(field), "analyzer": analyzer or SEARCH_ANALYZER.get(field, "peliasAdmin"), "text": text, "slop": slop, "gid": h["_id"], "es": h["_score"]}})

cmd = ["cargo", "run", "-q", "--release", "-p", "index", "--example", "compare_phrase", "--"] + dirs
out = subprocess.run(cmd, input="".join(json.dumps(c) + "\n" for c in cases), capture_output=True, text=True, check=True).stdout.splitlines()
bad, worst = [], 0.0
for c, line in zip(cases, out):
    e = json.loads(line)
    got = e.get("value")
    err = abs(got - c["es"]) / c["es"] if got is not None else float("inf")
    worst = max(worst, err)
    if err > 1e-3:
        bad.append((round(err, 4), c["field"], c["text"], c["slop"], c["gid"], c["es"], got if got is not None else e))
freq_bad = [(c["text"], c["slop"], c["gid"], c["freq"], phrase_freq(json.loads(l))) for c, l in zip(cases, out) if c["freq"] is None or phrase_freq(json.loads(l)) is None or abs(c["freq"] - phrase_freq(json.loads(l))) > 1e-4]
print(f"phrase freq: {len(cases) - len(freq_bad)} of {len(cases)} equal")
for b in freq_bad[:10]:
    print(b)
print(f"{len(cases)} (clause, document) pairs from {len(found)} clauses, {len(cases) - len(bad)} equal to 1e-3, max relative error {worst:.4g}")
for b in sorted(bad, reverse=True)[:15]:
    print(b)
