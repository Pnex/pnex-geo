# Writes the request paths of the load test: random Places of the Oracle Elasticsearch, for /v1/place, /v1/reverse,
# /v1/search (name and locality), /v1/autocomplete (the name, cut) and /v1/search/structured (address and locality).
# Usage: python3 -I tools/load/urls.py <es url> <count> <out.json>
import json, sys, urllib.parse, urllib.request

es, n, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
body = {"size": n, "_source": ["center_point", "name.default", "address_parts", "parent.locality"], "query": {"function_score": {"random_score": {"seed": 3, "field": "_seq_no"}}}}
req = urllib.request.Request(es + "/pelias/_search", json.dumps(body).encode(), {"Content-Type": "application/json"})
hits = json.load(urllib.request.urlopen(req))["hits"]["hits"]
place = [f"/v1/place?ids={h['_id']}" for h in hits]
reverse = []
for i, h in enumerate(hits):
    c = h["_source"]["center_point"]
    lat, lon = c["lat"] + ((i * 7919) % 1000) / 1000 * 0.009 - 0.0045, c["lon"] + ((i * 104729) % 1000) / 1000 * 0.009 - 0.0045
    reverse.append(f"/v1/reverse?point.lat={lat:.6f}&point.lon={lon:.6f}")
search, autocomplete, structured = [], [], []
for i, h in enumerate(hits):
    s = h["_source"]
    name = (s.get("name") or {}).get("default")
    name = name[0] if isinstance(name, list) else name
    loc = ((s.get("parent") or {}).get("locality") or [None])[0]
    if not name:
        continue
    q = lambda **p: urllib.parse.urlencode(p)
    search.append("/v1/search?" + q(text=name + (", " + loc if loc else "")))
    # Cut the name at 40 % to 90 % of its length, as a user who types.
    autocomplete.append("/v1/autocomplete?" + q(text=name[: max(2, len(name) * (4 + i % 6) // 10)]))
    a = s.get("address_parts") or {}
    if a.get("street"):
        structured.append("/v1/search/structured?" + q(address=" ".join(filter(None, [a.get("number"), a.get("street")])), locality=loc or "", country="BEL"))
json.dump({"place": place, "reverse": reverse, "search": search, "autocomplete": autocomplete, "search/structured": structured}, open(out, "w"))
