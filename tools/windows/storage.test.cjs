// Run via Test.cmd. Exercise the real Vue store and persistence module with an isolated IPC boundary.
const assert = require('node:assert/strict')
const path = require('node:path')
const { build } = require('esbuild')
const root = path.resolve(__dirname, '../..')
async function run() {
  const writes = [],
    exits = []
  let offline = true,
    fail = false,
    hold = null
  global.localStorage = { getItem: () => null, setItem: () => {} }
  global.testInvoke = async (name, p) => {
    switch (name) {
      case 'open_storage':
        if (offline) throw Error('load failed')
        return { firstRun: false, notices: [], library: { rules: [], folders: [], variables: [] } }
      case 'get_pause_status':
        return false
      case 'retry_storage':
        return
      case 'save_rules':
      case 'sync_vars':
        if (fail) throw Error('disk full')
        writes.push(p)
        if (hold) await hold
        return
      case 'finish_exit':
        exits.push(p)
        return
      default:
        throw Error(name)
    }
  }
  const bundle = await build({
    stdin: {
      contents:
        "export * from './src/ruleChecks'; export * from './src/persistence'; export * from './src/saveQueue'; export {store} from './src/store'",
      resolveDir: root,
    },
    bundle: true,
    write: false,
    platform: 'node',
    format: 'cjs',
    packages: 'external',
    plugins: [
      {
        name: 'mock',
        setup(b) {
          b.onResolve({ filter: /^(@tauri-apps\/api\/core|\.\/i18n)$/ }, (a) => ({
            path: a.path,
            namespace: 'mock',
          }))
          b.onLoad({ filter: /.*/, namespace: 'mock' }, (a) => ({
            contents: a.path.includes('i18n')
              ? 'export const i18n={global:{t:k=>k}}'
              : 'export const invoke=global.testInvoke',
          }))
        },
      },
    ],
  })
  const mod = { exports: {} }
  new Function('module', 'exports', 'require', bundle.outputFiles[0].text)(
    mod,
    mod.exports,
    require,
  )
  const { store, storage, loadStorage, flushAll, exitSafely, delayValue, applyView } = mod.exports
  const {checkRules, incomplete, usable} = mod.exports
  const a = {id:'a',trigger:'Пр',activation:'!',contents:['ok'],matchCase:false}
  const b = {...a,id:'b',trigger:'!пр',activation:'none',matchCase:true}
  assert.equal(checkRules([a,b]).get('a')[0].kind,'duplicate')
  for (const patch of [{isDeleted:true},{useEverywhere:false},{contents:['  ']},{activation:';'}])
    assert.equal(checkRules([a,{...b,...patch}]).size,0)
  assert.equal(checkRules([{...a,matchCase:true},b]).size,0)
  assert.equal(checkRules([a,{...a,id:'c',trigger:'Привет'}]).get('c')[0].kind,'prefix')
  assert.equal(checkRules([a,{...b,activation:'typo'}]).size,2)
  console.log('PASS conflicts include imported and typo rules, respect case, activation and manual mode')
  assert.ok(incomplete('{{ask: }}') && incomplete('{{date') && !incomplete('{{custom}}'))
  assert.ok(!usable('  ') && !usable('x\0') && usable(' ok '))
  console.log('PASS template hints and blank variants')
  await loadStorage()
  assert.equal(storage.ready, false)
  store.addShortcut()
  await new Promise((r) => setTimeout(r, 200))
  assert.equal(writes.length, 0)
  console.log('PASS failed load never writes')
  offline = false
  await loadStorage()
  await flushAll()
  assert.equal(writes.length, 0)
  console.log('PASS normal startup does not echo empty data')
  store.addShortcut()
  store.addShortcut()
  for (const raw of ['', '-1', '1.5', 'NaN', '3600001']) assert.equal(delayValue(raw), null)
  assert.equal(delayValue('0'), 0)
  store.shortcuts[1].description = 'other'
  await flushAll()
  assert.equal(writes.at(-1).rules[0].delay, 250)
  assert.equal(writes.at(-1).rules[1].description, 'other')
  console.log('PASS invalid delay stays out of the saved list')
  const before = writes.length
  applyView({
    firstRun: false,
    notices: [],
    library: { rules: writes.at(-1).rules, folders: [], variables: [] },
  })
  await flushAll()
  assert.equal(writes.length, before)
  console.log('PASS imported state does not echo')
  fail = true
  store.shortcuts[0].description = 'retry'
  await exitSafely()
  assert.equal(exits.length, 0)
  assert.ok(storage.rulesError)
  assert.equal(storage.locked, false)
  fail = false
  await flushAll()
  assert.equal(writes.at(-1).rules[0].description, 'retry')
  console.log('PASS failed write blocks exit and can be retried')
  let release
  hold = new Promise((r) => {
    release = r
  })
  store.shortcuts[0].description = 'first'
  const pending = flushAll()
  for (let n = 0; n < 100; n++) store.shortcuts[0].description = String(n)
  const exiting = exitSafely()
  assert.equal(exits.length, 0)
  release()
  await pending
  await exiting
  assert.equal(writes.at(-1).rules[0].description, '99')
  assert.deepEqual(exits, [{ discard: false }])
  console.log('PASS rapid edits and exit await the final write')
}
run().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
