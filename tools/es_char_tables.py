#!/usr/bin/env python3
"""Extracts per-character tables of Elasticsearch token filters (for example `lowercase`,
`icu_folding`) from a running Elasticsearch, as JSON {"<code point>": "<output>"} with only the
characters that change. Stdlib only.

Usage: es_char_tables.py <es url> <filter> > table.json
"""
import json
import sys
import unicodedata
import urllib.request

url, flt = sys.argv[1].rstrip("/"), sys.argv[2]
BATCH = 4000


def analyze(chars):
    # One character per token: the whitespace tokenizer splits on the spaces between them.
    text = " ".join(chars)
    body = json.dumps({"tokenizer": "whitespace", "filter": [flt], "text": text}).encode()
    req = urllib.request.Request(url + "/_analyze", body, {"content-type": "application/json"})
    tokens = json.load(urllib.request.urlopen(req))["tokens"]
    # Map each token back to its input character with the offsets (UTF-16 units in Java).
    starts, at = {}, 0
    for c in chars:
        starts[at] = c
        at += len(c.encode("utf-16-le")) // 2 + 1
    out = {c: "" for c in chars}  # a character without a token became empty
    for t in tokens:
        out[starts[t["start_offset"]]] = t["token"]
    return out


def assigned():
    for cp in range(0x110000):
        if 0xD800 <= cp <= 0xDFFF:
            continue
        c = chr(cp)
        if unicodedata.category(c) in ("Cn", "Cs", "Co") or c.isspace():
            continue
        if c in (" ", " ", " ", "\u0085"):
            continue
        yield c


chars = list(assigned())
table = {}
for i in range(0, len(chars), BATCH):
    for c, out in analyze(chars[i : i + BATCH]).items():
        if out != c:
            table[str(ord(c))] = out
    print(f"{min(i + BATCH, len(chars))}/{len(chars)}", file=sys.stderr, end="\r")
print(file=sys.stderr)
print(f"{flt}: {len(table)} characters change, Unicode {unicodedata.unidata_version} (Python)", file=sys.stderr)
json.dump(table, sys.stdout, ensure_ascii=False, sort_keys=True)
