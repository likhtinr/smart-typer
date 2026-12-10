import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

// Горячие клавиши приложения: хранятся в localStorage, применяются при старте
// (Rust регистрирует их через global-shortcut плагин).
//
// `pickerHotkey` / `pauseHotkey` — общие реактивные источники правды для всех
// компонентов главного окна (панель настроек, статус-бар): меняются при
// сохранении нового сочетания, UI обновляется без перезагрузки.

const STORAGE_KEY = 'picker-hotkey'
export const DEFAULT_HOTKEY = 'Ctrl+Alt+Space'

const PAUSE_STORAGE_KEY = 'pause-hotkey'
// Хоткей паузы по умолчанию не назначен (None в Rust) — пользователь включает сам
export const DEFAULT_PAUSE_HOTKEY = ''

export function getStoredHotkey(): string {
  return localStorage.getItem(STORAGE_KEY) || DEFAULT_HOTKEY
}

export function getStoredPauseHotkey(): string {
  return localStorage.getItem(PAUSE_STORAGE_KEY) || DEFAULT_PAUSE_HOTKEY
}

// Show only combinations confirmed by the native registration service.
export const pickerHotkey = ref('')
export const pauseHotkey = ref('')
export const pickerError = ref('')
export const pauseError = ref('')

async function actual() {
  const [picker,pause] = await invoke<[string,string]>('registered_shortcuts')
  pickerHotkey.value=picker
  pauseHotkey.value=pause
}
export async function registerHotkey(shortcut:string) {
  try {
    await invoke('set_picker_shortcut',{shortcut})
    localStorage.setItem(STORAGE_KEY,shortcut)
    pickerHotkey.value=shortcut
    pickerError.value=''
  } catch(e) {pickerError.value=String(e);await actual();throw e}
}
export async function registerPauseHotkey(shortcut:string) {
  try {
    await invoke('set_pause_shortcut',{shortcut:shortcut||null})
    if(shortcut)localStorage.setItem(PAUSE_STORAGE_KEY,shortcut)
    else localStorage.removeItem(PAUSE_STORAGE_KEY)
    pauseHotkey.value=shortcut
    pauseError.value=''
  } catch(e) {pauseError.value=String(e);await actual();throw e}
}
export async function applyStoredHotkey(){
  // Retain a failed preference so the user can retry after releasing a conflict.
  await registerHotkey(getStoredHotkey()).catch(()=>{})
  await registerPauseHotkey(getStoredPauseHotkey()).catch(()=>{})
}
