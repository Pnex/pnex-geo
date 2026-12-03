# Writes the request paths of the load test: random Places of the Oracle Elasticsearch, for /v1/place and /v1/reverse.
# Usage: python3 -I tools/load/urls.py <es url> <count> <out.json>
import json, sys, urllib.request

es, n, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
body = {"size": n, "_source": ["center_point"], "query": {"function_score": {"random_score": {"seed": 3, "field": "_seq_no"}}}}
req = urllib.request.Request(es + "/pelias/_search", json.dumps(body).encode(), {"Content-Type": "application/json"})
hits = json.load(urllib.request.urlopen(req))["hits"]["hits"]
place = [f"/v1/place?ids={h['_id']}" for h in hits]
reverse = []
for i, h in enumerate(hits):
    c = h["_source"]["center_point"]
    lat, lon = c["lat"] + ((i * 7919) % 1000) / 1000 * 0.009 - 0.0045, c["lon"] + ((i * 104729) % 1000) / 1000 * 0.009 - 0.0045
    reverse.append(f"/v1/reverse?point.lat={lat:.6f}&point.lon={lon:.6f}")
json.dump({"place": place, "reverse": reverse}, open(out, "w"))
