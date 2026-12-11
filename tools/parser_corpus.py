# Writes the corpus of the differential test of crates/parser (Rust) against the JS Pelias Parser: one JSON string per line.
# Usage: python3 -I tools/parser_corpus.py <pelias-src dir> <N Elasticsearch documents> > corpus.jsonl
# Sources: random Places of the Oracle Elasticsearch, the `in.text` of the acceptance tests,
# the inputs of the JS tests (pelias-parser/test), and some edge cases.
import glob, json, random, re, sys, urllib.request
SRC, N = sys.argv[1], int(sys.argv[2])
texts = []
def add(t):
    if isinstance(t, str): texts.append(t)

hits = json.load(urllib.request.urlopen(urllib.request.Request(
    "http://localhost:9200/pelias/_search",
    json.dumps({"size": N, "_source": ["name.default", "parent.locality", "address_parts", "layer"],
                "query": {"function_score": {"random_score": {"seed": 11, "field": "_seq_no"}}}}).encode(),
    {"Content-Type": "application/json"})))["hits"]["hits"]
for i, h in enumerate(hits):
    s = h["_source"]
    name = s.get("name", {}).get("default")
    name = name[0] if isinstance(name, list) else name
    loc = (s.get("parent", {}).get("locality") or [None])[0]
    a = s.get("address_parts") or {}
    if name:
        add(name)
        if loc: add(f"{name}, {loc}")
        add(name[: max(1, len(name) * (1 + i % 3) // 4)])  # prefix, as autocomplete
    if a.get("street"):
        num, street, zip_ = a.get("number"), a["street"], a.get("zip")
        if num:
            add(f"{num} {street}")
            if loc: add(f"{num} {street}, {loc}")
            add(" ".join(filter(None, [street, num, zip_, loc])))
        add(f"{street}, {zip_ or ''} {loc or ''}".strip())

for f in sorted(glob.glob(f"{SRC}/acceptance-tests/test_cases/*.json")):
    for t in json.load(open(f)).get("tests", []):
        add(t.get("in", {}).get("text"))

# inputs of the JS tests: assert('text', ...) or assert("text", ...)
lit = re.compile(r"""assert\(\s*(?:'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)")""")
for f in sorted(glob.glob(f"{SRC}/pelias-parser/test/*.test.js")):
    for m in lit.finditer(open(f).read()):
        single, double = m.groups()
        add(json.loads('"' + (double if single is None else single.replace("\\'", "'").replace('"', '\\"')) + '"'))

# edge cases: unicode, long texts, delimiters, empty sections
add_all = ["", " ", ",", " , ,, ", "-", "a", "1", "10", "10a", "#4", "Main St & 2nd Ave", "SW 6th & Pine",
    "Foo St and Bar St", "Foo and Bar", "1 Main St Apt 4B", "Unit 12 3 Smith St", "Straße 5, 10115 Berlin",
    "İstanbul Caddesi 5", "ΣΟΦΟΚΛΕΟΥΣ 10, ΑΘΗΝΑ", "Café 🍕 Pizza, Paris", "🍕🍕 1 rue 🍕, Lyon", "東京都渋谷区",
    "\"Quoted\" Name, «Paris»", "a\tb\nc", "rue du 4 septembre, 75002 paris", "10 bis rue de Rivoli",
    "1234 AB Amsterdam", "1234 SA Amsterdam", "SW1A 1AA London", "N453 W350N5337", "6N23 Main", "1/135 Main St",
    "10-19a Main", "12345-6789", "00-950 Warszawa", "1200-001 Lisboa", "Grolmanstraße 12, Berlin",
    "Broadway Market, London", "University of Somewhere", "Donald W. Reynolds Stadium",
    "x" * 200, "rue " * 60, ("a b c d e f g h i j k l " * 12)[:150], "1 2 3 4 5 6 7 8 9 10 11 12",
    "Saint-Jean-de-Luz Pyrénées-Atlantiques", "Aleja 11 Listopada 5, Warszawa", "Rua Godinho de Faria 1200"]
for t in add_all: add(t)

# random mixes of the words above, with commas: many solutions with equal scores test the sort order
words = [w for t in texts for w in t.replace(",", " ").split()]
rng = random.Random(5)
admin = ["Paris", "London", "Berlin", "CA", "TX", "USA", "France", "Bruxelles", "New York", "Main St", "&", "and", "Apt"]
for _ in range(N):
    parts = rng.sample(words, rng.randint(2, 9)) + rng.sample(admin, rng.randint(0, 3))
    rng.shuffle(parts)
    add(" ".join(p + ("," if rng.random() < 0.2 else "") for p in parts))

seen = set()
for t in texts:
    if t not in seen:
        seen.add(t)
        print(json.dumps(t, ensure_ascii=False))
print(f"{len(seen)} texts", file=sys.stderr)
