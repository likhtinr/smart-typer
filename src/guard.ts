import { reactive, computed } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { pickerError, pauseError } from './hotkey'

type Policy = { manualOnly: boolean; excluded: string[] }
type Status = {
  policy: Policy; temporary: string[]; error: string; lastApp: string
  field: 'normal' | 'password' | 'unknown'
  listener: 'waiting' | 'running' | 'failed'; listenerError: string
}
export const input = reactive<Status & { offline: string; busy: boolean; saveError: string }>({
  policy: { manualOnly: false, excluded: [] }, temporary: [], error: '', lastApp: '',
  field: 'unknown', listener: 'waiting', listenerError: '', offline: '', busy: false, saveError: ''
})
export const settingsOpen = reactive({ value: false })
export const issues = computed(() => [input.error, input.offline, input.listenerError, pickerError.value, pauseError.value].filter(Boolean))
let version = 0
export async function refreshInput() {
  const request = ++version
  try {
    const status = await invoke<Status>('input_status')
    if (request === version) Object.assign(input, status, { offline: '' })
  } catch (e) { if (request === version) input.offline = String(e) }
}
export async function saveInput(policy: Policy, temporary: string[]) {
  if (input.busy) return false
  input.busy = true
  input.saveError = ''
  try {
    await invoke('set_input_policy', { policy, temporary })
    await refreshInput()
    return !input.offline
  } catch (e) { input.saveError = String(e); return false }
  finally { input.busy = false }
}
