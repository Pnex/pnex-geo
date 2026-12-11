// Writes the final dictionaries of the Pelias Parser (pelias/parser 5.0.0) to crates/parser/resources.
// Usage: node tools/parser_dict.js <pelias-parser dir>
// It loads each classifier of the JS parser and writes its index after setup(),
// so the Rust port does not have to port the loaders, the blacklists and `pluralize`.
const fs = require('fs')
const path = require('path')
const src = path.resolve(process.argv[2])
const out = path.join(__dirname, '..', 'crates', 'parser', 'resources')
const req = (p) => require(path.join(src, p))
const assert = require('assert')

const write = (name, keys) => {
  keys = [...keys]
  keys.forEach(k => assert(!k.includes('\n') && k.length > 0, k))
  keys.sort()
  fs.writeFileSync(path.join(out, `${name}.txt`), keys.join('\n') + '\n')
}
const index = (file, field = 'index') => Object.keys(new (req(`classifier/${file}`))()[field])

write('street_prefix', index('StreetPrefixClassifier'))
write('street_suffix', index('StreetSuffixClassifier'))
write('road_type', index('RoadTypeClassifier'))
write('compound_street', index('CompoundStreetClassifier', 'suffixes'))
write('directional', index('DirectionalClassifier'))
write('stop_word', index('StopWordClassifier', 'stopWords'))
write('person', index('PersonClassifier'))
write('given_name', index('GivenNameClassifier'))
write('surname', index('SurnameClassifier'))
write('personal_suffix', index('PersonalSuffixClassifier'))
write('personal_title', index('PersonalTitleClassifier'))
write('chain', index('ChainClassifier'))
write('place', index('PlaceClassifier'))
write('subdivision', index('SubdivisionClassifier'))

// the Rust port gives every toponym the meta {langs: {en: true}}
const toponym = new (req('classifier/ToponymClassifier'))().index
Object.values(toponym).forEach(v => assert.deepStrictEqual(Object.keys(v.langs), ['en']))
write('toponym', Object.keys(toponym))

const wof = new (req('classifier/WhosOnFirstClassifier'))().tokens
for (const placetype of ['locality', 'region', 'country']) { write(`wof_${placetype}`, wof[placetype]) }

// the Rust port hard-codes these postcode patterns
const zips = new (req('classifier/PostcodeClassifier'))().data.map(r => r.zip)
assert.strictEqual(zips.length, 15)

// remove-accents: the order of the keys is the order of the regex alternation, keep it
const ra = fs.readFileSync(path.join(src, 'node_modules/remove-accents/index.js'), 'utf8')
const map = new Function(ra.slice(0, ra.indexOf('var chars')) + 'return characterMap')()
const rows = Object.entries(map).map(([k, v]) => { assert(!/[\t\n]/.test(k + v)); return `${k}\t${v}` })
fs.writeFileSync(path.join(out, 'remove_accents.tsv'), rows.join('\n') + '\n')
