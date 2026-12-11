// Parse each line of stdin (a JSON string) with the JS Pelias Parser and print one JSON line per text,
// as crates/parser/examples/parse_lines.rs. The mean parse time goes to stderr.
// Usage: node tools/parser_node.js <pelias-parser dir> < corpus.jsonl > out.jsonl
const path = require('path')
const src = path.resolve(process.argv[2])
const Tokenizer = require(path.join(src, 'tokenization/Tokenizer'))
const AddressParser = require(path.join(src, 'parser/AddressParser'))
const parser = new AddressParser()
const parse = (text) => { const t = new Tokenizer(text); parser.classify(t); parser.solve(t); return t }
parse('warm up, 1 main street, paris')

const lines = require('fs').readFileSync(0, 'utf8').split('\n').filter(l => l.length)
const out = []
let total = 0n
for (const line of lines) {
  const text = JSON.parse(line)
  const t0 = process.hrtime.bigint()
  const tok = parse(text)
  total += process.hrtime.bigint() - t0
  out.push(JSON.stringify({
    solutions: tok.solution.map(s => ({
      score: s.score,
      pairs: s.pair.map(p => [p.classification.label, p.span.body, p.span.start, p.span.end]),
      mask: s.mask(tok)
    }))
  }))
}
process.stdout.write(out.join('\n') + '\n')
process.stderr.write(`node: ${lines.length} texts, mean parse time ${(Number(total) / 1e3 / Math.max(1, lines.length)).toFixed(1)} µs\n`)
