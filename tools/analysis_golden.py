#!/usr/bin/env python3
"""Writes the golden tokens of the Pelias analyzers, from the Elasticsearch of the Oracle.

The texts come from Oracle dump files (names, address parts, parent names), plus fixed hard
cases. For each analyzer: one NDJSON line per text, [text, [[token, position], ...]].
Stdlib only.

Usage: analysis_golden.py <es url> <out dir> <dump.ndjson>...
"""
import concurrent.futures
import json
import os
import random
import sys
import urllib.request

url, out_dir, dumps = sys.argv[1].rstrip("/"), sys.argv[2], sys.argv[3:]
PER_FIELD = 4000

HARD = [
    "foo-bar baz/42", "foo-bar\tbaz/42", "foo---bar baz/42", "foo—bar baz/42", "foo-bar baz\\42",
    "๐๑๒๓๔๕๖๗ ๘๙", "john doe42", "é ß æ ł ɰ", "F", " f ", "26t", "26th", "1st 2nd 3rd 4th 11th 21st 112th",
    "1 1 1", " / / ", "mcdonalds", "McDonald's", "peoples", ".`‘’‛-_=?'|\"(){}[]<>*#&^$@!~:;+《》—－，。‹›⹂〝〞、：；！·？„“”‟）（【】［］●«»",
    "½ ¼ ① ﬁ Ⅻ ㎡", "İstanbul ΣΟΦΟΣ ǅ", "Straße Œuvre", "St. Paul's", "1st Rue Saint-Gilles, Bruxelles",
    "N Main St", "Rue de l'Église", "Sint-Pieters-Leeuw", "B-1000", "1000AB", "12a", "12-14", "12 bis",
    "  ", "", "Москва", "北京市朝阳区", "ร้าน", "a" * 30,
]


def texts():
    fields = {"name": set(), "street": set(), "number": set(), "zip": set(), "unit": set(), "admin": set()}
    for path in dumps:
        with open(path, encoding="utf-8") as f:
            for line in f:
                d = json.loads(line)
                s = d.get("_source", d)
                for v in (s.get("name") or {}).values():
                    fields["name"].update(v if isinstance(v, list) else [v])
                for k, v in (s.get("address_parts") or {}).items():
                    if k in fields:
                        fields[k].update(v if isinstance(v, list) else [v])
                for k, v in (s.get("parent") or {}).items():
                    if not k.endswith(("_id", "_a", "_source")):
                        fields["admin"].update(x for x in v if x)
    rng = random.Random(42)
    return {k: rng.sample(sorted(v), min(PER_FIELD, len(v))) for k, v in fields.items()}


ANALYZERS = {
    "peliasQuery": ["name", "street", "admin"],
    "peliasZip": ["zip"],
    "peliasUnit": ["unit", "number"],
    "peliasHousenumber": ["number"],
    "peliasPhrase": ["name", "street"],
    "peliasStreet": ["street"],
    "peliasAdmin": ["admin"],
    "peliasIndexOneEdgeGram": ["name"],
}


def analyze(analyzer, text):
    body = json.dumps({"analyzer": analyzer, "text": text}).encode()
    req = urllib.request.Request(url + "/pelias/_analyze", body, {"content-type": "application/json"})
    tokens = json.load(urllib.request.urlopen(req))["tokens"]
    return [text, [[t["token"], t["position"]] for t in tokens]]


corpus = texts()
os.makedirs(out_dir, exist_ok=True)
with concurrent.futures.ThreadPoolExecutor(16) as pool:
    for analyzer, fields in ANALYZERS.items():
        items = list(dict.fromkeys(HARD + [t for f in fields for t in corpus[f]]))
        rows = list(pool.map(lambda t: analyze(analyzer, t), items))
        with open(os.path.join(out_dir, analyzer + ".ndjson"), "w", encoding="utf-8") as out:
            for r in rows:
                out.write(json.dumps(r, ensure_ascii=False) + "\n")
        print(f"{analyzer}: {len(rows)} texts", file=sys.stderr)
