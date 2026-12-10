// Check the entire Tauri/minisign ED signature, including the trusted comment.
const fs = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')
const assert = require('node:assert/strict')
const root = path.resolve(__dirname, '../..')
const config = JSON.parse(fs.readFileSync(path.join(root, 'src-tauri/tauri.conf.json'), 'utf8'))
const b64 = (s) => Buffer.from(s.trim(), 'base64')
const lines = (s) => b64(s).toString('utf8').trimEnd().split(/\r?\n/)
const key = b64(lines(config.plugins.updater.pubkey)[1])
assert.equal(key.length, 42)
assert.equal(key.subarray(0, 2).toString(), 'Ed')
const publicKey = crypto.createPublicKey({
  key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), key.subarray(10)]),
  format: 'der',
  type: 'spki',
})
function verify(file, signature) {
  const parts = lines(fs.readFileSync(signature, 'utf8'))
  assert.equal(parts.length, 4)
  const packet = b64(parts[1])
  assert.equal(packet.length, 74)
  assert.equal(packet.subarray(0, 2).toString(), 'ED')
  assert.ok(packet.subarray(2, 10).equals(key.subarray(2, 10)), 'Unexpected signing key')
  const sig = packet.subarray(10)
  const digest = crypto.createHash('blake2b512').update(fs.readFileSync(file)).digest()
  assert.ok(crypto.verify(null, digest, publicKey, sig), 'Invalid payload signature')
  const prefix = 'trusted comment: '
  assert.ok(parts[2].startsWith(prefix))
  const signed = Buffer.concat([sig, Buffer.from(parts[2].slice(prefix.length))])
  assert.ok(crypto.verify(null, signed, publicKey, b64(parts[3])), 'Invalid trusted comment')
}
function checkSecret() {
  const os = require('node:os')
  const { spawnSync } = require('node:child_process')
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY || !process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD)
    throw Error('Configure both V2 signing secrets')
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'shustropis-check-'))
  const file = path.join(dir, 'challenge.txt')
  try {
    fs.writeFileSync(file, crypto.randomBytes(48))
    const result = spawnSync(
      process.execPath,
      [path.join(root, 'node_modules/@tauri-apps/cli/tauri.js'), 'signer', 'sign', file],
      { stdio: 'ignore', timeout: 60000 },
    )
    assert.equal(result.status, 0, 'Signing challenge failed')
    verify(file, file + '.sig')
  } finally {
    for (const f of [file + '.sig', file]) if (fs.existsSync(f)) fs.unlinkSync(f)
    fs.rmdirSync(dir)
  }
}
verify(path.join(__dirname, 'proof.txt'), path.join(__dirname, 'proof.signature'))
if (process.argv[2] === '--check-secret') checkSecret()
else if (process.argv[2]) verify(process.argv[2], process.argv[3] || process.argv[2] + '.sig')
console.log(
  'Verified updater signature. Public key SHA-256 (decoded 42-byte packet): ' +
    crypto.createHash('sha256').update(key).digest('hex'),
)
