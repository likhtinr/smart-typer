import { reactive, computed, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { store, type ShortcutRule, type Folder, type UserVar } from './store'
import { makeWriter, delayValue } from './saveQueue'
import { i18n } from './i18n'
export interface StorageView {
  library: { rules: ShortcutRule[]; folders: Folder[]; variables: UserVar[] }
  notices: string[]
  firstRun: boolean
}
export const storage = reactive({
  ready: false,
  loading: false,
  locked: false,
  loadError: '',
  notice: '',
  systemError: '',
  rulesError: '',
  varsError: '',
  rulesPending: false,
  varsPending: false,
  exitFailed: false,
})
export const problem = computed(() =>
  [storage.rulesError, storage.varsError, storage.systemError].filter(Boolean).join(' · '),
)
let previous = new Map<string, ShortcutRule>()
const rules = makeWriter(
  () => JSON.stringify({ rules: store.shortcuts, folders: store.folders }),
  async (json) => {
    const data = JSON.parse(json) as Pick<StorageView['library'], 'rules' | 'folders'>
    const ids = new Set<string>()
    for (const r of data.rules) {
      const old = previous.get(r.id)
      if (
        !r.id ||
        ids.has(r.id) ||
        typeof r.delay !== 'number' ||
        (r.delay !== old?.delay && delayValue(String(r.delay)) === null) ||
        (r.trigger !== old?.trigger && [...r.trigger].length > 100) ||
        !Array.isArray(r.contents) ||
        (r.activation !== old?.activation && ![';', '!', 'none', 'typo', ''].includes(r.activation))
      )
        throw Error(i18n.global.t('disk.invalid') + ' ' + r.trigger)
      ids.add(r.id)
    }
    const names = data.folders.map((f) => f.name.trim().toLowerCase())
    if (names.some((n) => !n || [...n].length > 200) || new Set(names).size !== names.length)
      throw Error(i18n.global.t('disk.folder'))
    await invoke('save_rules', data)
    previous = new Map(data.rules.map((r) => [r.id, r]))
  },
  (pending, error) => {
    storage.rulesPending = pending
    storage.rulesError = error
  },
)
const vars = makeWriter(
  () => JSON.stringify(store.userVars),
  async (json) => {
    const list = JSON.parse(json) as UserVar[]
    const names = list.map((v) => v.name.trim().toLowerCase())
    if (
      names.some((n) => !n || [...n].length > 100 || n.includes('{{') || n.includes('}}')) ||
      new Set(names).size !== names.length
    )
      throw Error(i18n.global.t('disk.variable'))
    await invoke('sync_vars', { vars: list })
  },
  (pending, error) => {
    storage.varsPending = pending
    storage.varsError = error
  },
)
export const flushVars = vars.flush
let applying = false
watch(
  () => [store.shortcuts, store.folders],
  () => {
    if (storage.ready && !applying) rules.changed()
  },
  { deep: true, flush: 'sync' },
)
watch(
  () => store.userVars,
  () => {
    if (storage.ready && !applying) vars.changed()
  },
  { deep: true, flush: 'sync' },
)

export function applyView(v: StorageView) {
  applying = true
  try {
    store.shortcuts = v.library.rules
    store.folders = v.library.folders
    store.userVars = v.library.variables
    for (const item of store.userVars) if (!item.id) item.id = crypto.randomUUID()
    store.migrateFolderIds()
    store.restoreOrphanFolders()
    store.activeId =
      store.shortcuts.find((r) => !r.isDeleted && r.activation !== 'typo')?.id ?? null
    store.showTrash = false
    storage.notice = v.notices.join(' ')
    previous = new Map(store.shortcuts.map((r) => [r.id, { ...r }]))
    rules.baseline()
    vars.baseline()
    storage.ready = true
  } finally {
    applying = false
  }
}
export async function loadStorage() {
  if (storage.loading || storage.ready) return
  storage.loading = true
  storage.loadError = ''
  try {
    let result: StorageView | undefined
    for (let i = 0; i < 4; i++) {
      try {
        result = await invoke<StorageView>('open_storage')
        break
      } catch (e) {
        if (i === 3) throw e
        await new Promise((r) => setTimeout(r, 250))
      }
    }
    store.isPaused = await invoke<boolean>('get_pause_status')
    applyView(result!)
    if (result!.firstRun) store.seedTypoDictIfNeeded()
  } catch (e) {
    storage.loadError = String(e)
  } finally {
    storage.loading = false
  }
}
export async function flushAll() {
  if (!storage.ready) throw Error(storage.loadError || i18n.global.t('disk.loading'))
  const results = await Promise.allSettled([rules.flush(), vars.flush(), invoke('retry_storage')])
  storage.systemError = results[2].status === 'rejected' ? String(results[2].reason) : ''
  if (problem.value) throw Error(problem.value)
}
export async function retry() {
  try {
    await flushAll()
    storage.exitFailed = false
  } catch {
    /* errors remain visible */
  }
}
export async function exitSafely(discard = false) {
  if (storage.locked || storage.loading) return
  storage.locked = true
  storage.exitFailed = false
  try {
    if (storage.ready && !discard) await flushAll()
    await invoke('finish_exit', { discard })
  } catch (e) {
    if (!problem.value) storage.systemError = String(e)
    storage.locked = false
    storage.exitFailed = true
  }
}
