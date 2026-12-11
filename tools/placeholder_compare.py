# Compares crates/placeholder with the Placeholder of the Oracle (http://127.0.0.1:4100/parser/search).
# Usage:
#   python3 -I tools/placeholder_corpus.py <admin-be.db> 600 > corpus.jsonl
#   cargo build --release -p placeholder --example placeholder
#   target/release/examples/placeholder - 85632997 <admin-be.db> <postalcode-be.db> < corpus.jsonl > rust.jsonl
#   python3 -I tools/placeholder_compare.py corpus.jsonl rust.jsonl [show]
# It compares the id lists (ids and order) and the full JSON of each result.
# An HTTP 500 of the Oracle must be an error of the Rust search.
import json, sys, time, urllib.error, urllib.parse, urllib.request

corpus = [json.loads(l) for l in open(sys.argv[1], encoding="utf-8")]
rust = [json.loads(l) for l in open(sys.argv[2], encoding="utf-8")]
SHOW = len(sys.argv) > 3
assert len(corpus) == len(rust), (len(corpus), len(rust))

def oracle(q):
    url = "http://127.0.0.1:4100/parser/search?" + urllib.parse.urlencode(q)
    t = time.perf_counter()
    try:
        body = urllib.request.urlopen(url).read()
        return json.loads(body), time.perf_counter() - t
    except urllib.error.HTTPError as e:
        e.read()
        return {"error": e.code}, time.perf_counter() - t

same_ids = same_json = errors = empty = 0
total_time = 0.0
for q, r in zip(corpus, rust):
    o, dt = oracle(q)
    total_time += dt
    if isinstance(o, dict):
        ok = "error" in r
        errors += ok
        same_ids += ok
        same_json += ok
        if not ok and SHOW:
            print("ORACLE ERROR", json.dumps(q, ensure_ascii=False))
        continue
    r = r.get("results", r)
    empty += not o
    ids_o, ids_r = [x["id"] for x in o], [x["id"] for x in r] if isinstance(r, list) else r
    same_ids += ids_o == ids_r
    same_json += o == r
    if o != r and SHOW:
        print(json.dumps(q, ensure_ascii=False), "\n  oracle", ids_o[:10], "\n  rust  ", ids_r[:10])
        if ids_o == ids_r:
            for a, b in zip(o, r):
                if a != b:
                    print("  first different result:\n   ", json.dumps(a, ensure_ascii=False)[:600], "\n   ", json.dumps(b, ensure_ascii=False)[:600])
                    break
n = len(corpus)
print(f"{n} texts ({empty} with no result, {errors} HTTP 500 of the Oracle)")
print(f"same id list: {same_ids} of {n}, same JSON: {same_json} of {n}")
print(f"Oracle mean HTTP time per text: {total_time / n * 1000:.2f} ms")
