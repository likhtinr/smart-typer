// Offline recovery. Never merge into or overwrite a profile.
const fs = require('node:fs'),
  path = require('node:path'),
  assert = require('node:assert/strict')
const [file, out] = process.argv.slice(2)
if (!file || !out) throw Error('Usage: node restore-snapshot.cjs SNAPSHOT.json NEW_EMPTY_PATH')
const files = JSON.parse(fs.readFileSync(file, 'utf8'))
const names = ['shortcuts.json', 'folders.json', 'variables.json', 'counters.json', 'stats.json']
assert.deepEqual(Object.keys(files).sort(), [...names].sort())
for (const [i, n] of names.entries()) {
  assert.equal(typeof files[n], 'string')
  const v = JSON.parse(files[n].replace(/^\uFEFF/, ''))
  assert.ok(v && typeof v === 'object' && Array.isArray(v) === i < 3)
}
fs.mkdirSync(out, { recursive: false })
for (const n of names) {
  const dest = path.join(out, n)
  fs.writeFileSync(dest, files[n], { flag: 'wx' })
  assert.equal(fs.readFileSync(dest, 'utf8'), files[n])
}
console.log('Verified 5 extracted files in', path.resolve(out))
