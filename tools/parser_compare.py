# Compares the output of the Rust parser (crates/parser) with the JS Pelias Parser on a corpus.
# Usage:
#   python3 -I tools/parser_corpus.py <pelias-src dir> 800 > corpus.jsonl
#   node tools/parser_node.js <pelias-src dir>/pelias-parser < corpus.jsonl > node.jsonl
#   cargo run --release -p parser --example parse_lines < corpus.jsonl > rust.jsonl
#   python3 -I tools/parser_compare.py corpus.jsonl node.jsonl rust.jsonl [show]
# It compares the best solution and the full solution list: labels, bodies, positions, masks, scores rounded to 6 digits.
import json, sys
corpus, node, rust = ([json.loads(l) for l in open(f, encoding="utf-8")] for f in sys.argv[1:4])
SHOW = len(sys.argv) > 4
assert len(corpus) == len(node) == len(rust), (len(corpus), len(node), len(rust))
def norm(out):
    return [(round(s["score"], 6), [tuple(p) for p in s["pairs"]], s["mask"]) for s in out["solutions"]]
best = full = 0
for text, n, r in zip(corpus, node, rust):
    n, r = norm(n), norm(r)
    best += n[:1] == r[:1]
    full += n == r
    if n != r and SHOW:
        print(json.dumps(text, ensure_ascii=False))
        for i in range(max(len(n), len(r))):
            a, b = (n[i] if i < len(n) else None), (r[i] if i < len(r) else None)
            if a != b: print(f"  #{i} node {a}\n  #{i} rust {b}")
total = len(corpus)
print(f"{total} texts: same best solution {best} ({best / total:.2%}), same full solution list {full} ({full / total:.2%})")
