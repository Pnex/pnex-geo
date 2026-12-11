# Writes the corpus of the differential test of crates/placeholder against the Placeholder of the Oracle:
# one JSON object {"text": ..., "lang": ...} per line ("lang" is absent for a search without lang).
# Usage: python3 -I tools/placeholder_corpus.py <whosonfirst-data-admin-be-latest.db> <N Elasticsearch addresses> > corpus.jsonl
# Sources: the names of the WOF Admin areas in all languages, "locality, region",
# "neighbourhood locality", postcodes, abbreviations, typos and prefixes,
# the admin parts of real addresses of the Oracle Elasticsearch, and some edge cases.
import json, random, sqlite3, sys, urllib.request

DB, N = sys.argv[1], int(sys.argv[2])
rnd = random.Random(7)
LANGS = ["eng", "fra", "nld", "deu", "spa", "rus", "FRA", "fr", "xxx", "ara"]
out, seen = [], set()

def add(text, lang=None):
    if not isinstance(text, str) or (text, lang) in seen:
        return
    seen.add((text, lang))
    out.append({"text": text} if lang is None else {"text": text, "lang": lang})

def add_both(text):
    add(text)
    add(text, rnd.choice(LANGS))

db = sqlite3.connect(DB)
rows = db.execute("""SELECT spr.placetype, geojson.body FROM geojson JOIN spr ON geojson.id = spr.id
    WHERE spr.is_deprecated = 0 AND spr.is_superseded = 0 AND geojson.is_alt != 1
    AND spr.placetype IN ('country','macroregion','region','county','localadmin','locality','borough','macrohood','neighbourhood')""").fetchall()
places = {}
for placetype, body in rows:
    p = json.loads(body)["properties"]
    p["_names"] = [n for k, v in p.items() if k.startswith("name:") and isinstance(v, list) for n in v if isinstance(n, str)]
    places[p["wof:id"]] = p
by_type = {}
for p in places.values():
    by_type.setdefault(p["wof:placetype"], []).append(p)

def parent(p, placetype):
    for h in p.get("wof:hierarchy") or []:
        pid = h.get(placetype + "_id")
        if pid in places:
            return places[pid]

def typo(s):
    if len(s) < 4:
        return s
    i = rnd.randrange(1, len(s) - 1)
    kind = rnd.randrange(3)
    if kind == 0:
        return s[:i] + s[i + 1:]                      # deletion
    if kind == 1:
        return s[:i] + s[i + 1] + s[i] + s[i + 2:]    # swap
    return s[:i] + rnd.choice("aeiouxz") + s[i:]      # insertion

# Names in all languages: the default name of each big place, and a sample of other names.
for placetype in ["country", "macroregion", "region", "county", "localadmin"]:
    for p in by_type.get(placetype, []):
        add_both(p["wof:name"])
        for n in rnd.sample(p["_names"], min(6, len(p["_names"]))):
            add(n)
for placetype in ["locality", "borough", "macrohood", "neighbourhood"]:
    ps = by_type.get(placetype, [])
    for p in rnd.sample(ps, min(250, len(ps))):
        add_both(p["wof:name"])
        if p["_names"]:
            add(rnd.choice(p["_names"]), rnd.choice(LANGS))

# Combinations of a place and its parents.
locs = by_type.get("locality", [])
for p in rnd.sample(locs, min(300, len(locs))):
    for placetype, sep in [("region", ", "), ("county", " "), ("country", ", "), ("localadmin", " ")]:
        q = parent(p, placetype)
        if q:
            add(p["wof:name"] + sep + q["wof:name"], rnd.choice([None, "eng", "fra", "nld"]))
hoods = by_type.get("neighbourhood", [])
for p in rnd.sample(hoods, min(200, len(hoods))):
    q = parent(p, "locality")
    if q:
        add(p["wof:name"] + " " + q["wof:name"])
        add(p["wof:name"] + ", " + q["wof:name"] + ", Belgium", rnd.choice([None, "fra"]))
    if q and q["_names"]:
        add(p["wof:name"] + " " + rnd.choice(q["_names"]))
# A child after its parent, and two unrelated places.
for p in rnd.sample(locs, min(100, len(locs))):
    q = parent(p, "region")
    if q:
        add(q["wof:name"] + " " + p["wof:name"])
    add(p["wof:name"] + " " + rnd.choice(locs)["wof:name"])

# Abbreviations and codes.
for p in places.values():
    for k in ["wof:shortcode", "wof:abbreviation"]:
        if isinstance(p.get(k), str):
            add_both(p[k])
for t in ["BE", "BEL", "be", "Belgique", "België", "Belgien", "VLG", "WAL", "BRU", "BU", "Bxl", "Brussel", "Bruxelles", "Brüssel"]:
    add_both(t)

# Typos and prefixes.
for p in rnd.sample(locs, min(250, len(locs))):
    n = p["wof:name"]
    add(typo(n))
    add(n[: max(2, len(n) * rnd.randrange(1, 4) // 4)])
    add(n.upper())
    add(n.lower() + "&")  # the partial token suffix of `mode=live`

# Admin parts of real addresses (the text that the API sends when it parsed a street).
hits = json.load(urllib.request.urlopen(urllib.request.Request(
    "http://localhost:9200/pelias/_search",
    json.dumps({"size": N, "_source": ["parent", "address_parts"],
                "query": {"function_score": {"query": {"term": {"layer": "address"}},
                                             "random_score": {"seed": 3, "field": "_seq_no"}}}}).encode(),
    {"Content-Type": "application/json"})))["hits"]["hits"]
for h in hits:
    s, a = h["_source"].get("parent", {}), h["_source"].get("address_parts") or {}
    first = lambda k: (s.get(k) or [None])[0]
    hood, loc, region, zip_ = first("neighbourhood"), first("locality"), first("region"), a.get("zip")
    parts = [x for x in [hood, loc, region] if x]
    if parts:
        add(" ".join(parts), rnd.choice([None, "eng", "fra", "nld", "deu"]))
    if loc:
        add(f"{zip_} {loc}" if zip_ else loc)
        add(f"{a.get('street', '')} {loc}")
    if zip_:
        add(zip_)

# Edge cases: empty, punctuation, digits, other scripts, the designation rules.
for t in ["", " ", ",", "-", "&", "-1", "1000", "B-1000", "Saint-Gilles", "Sint-Gillis", "St Gilles", "Sainte-Ode",
          "Mont-Saint-Guibert", "Fort", "Brussels (City)", "Liège - Luik", "Antwerpen [stad]", "'s-Gravenwezel",
          "Брюссель", "布鲁塞尔", "بروكسل", "ブリュッセル", "Ελλάδα", "City of Brussels", "Brussels City", "Namur County",
          "County of Namur", "elsene gent&", "Schaerbeek Schaarbeek", "Ixelles Elsene", "a" * 300, "gent gent gent gent gent gent gent"]:
    add_both(t)

for q in out:
    print(json.dumps(q, ensure_ascii=False))
