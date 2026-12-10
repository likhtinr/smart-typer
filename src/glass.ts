// Настройка нативного «стекла» (Mica/Acrylic/Vibrancy).
// Хранится в localStorage, синхронизируется с Rust, который применяет/снимает
// эффект на всех окнах (main/picker/ask) и обновляет glass_ok.
//
// Класс `native-glass` на <html> делает фон CSS прозрачным, чтобы эффект был
// виден; без него фон непрозрачный (см. styles.css). Класс управляется по
// событию `glass-status` из Rust — единый источник правды о том, применился
// ли эффект на самом деле.

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

const STORAGE_KEY = 'app-glass'

export function isGlassEnabled(): boolean {
  // По умолчанию стекло включено
  const stored = localStorage.getItem(STORAGE_KEY)
  return stored === null ? true : stored === '1'
}

export function setGlassEnabled(enabled: boolean) {
  localStorage.setItem(STORAGE_KEY, enabled ? '1' : '0')
}

/** Текущий выбор темы пользователя: 'light' | 'dark' | 'system'. */
export function getThemeChoice(): 'light' | 'dark' | 'system' {
  const v = localStorage.getItem('app-theme')
  return v === 'dark' || v === 'light' ? v : 'system'
}

/** Фактически тёмная тема? (для 'system' — по prefers-color-scheme ОС) */
export function isDarkResolved(): boolean {
  const choice = getThemeChoice()
  return (
    choice === 'dark' ||
    (choice === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches)
  )
}

/**
 * Тема для Rust: null = «системная» — окно и Mica следуют теме ОС.
 * Явно передавать dark/light нельзя в системном режиме: set_theme(Some(...))
 * перезаписывает prefers-color-scheme webview, и matchMedia перестаёт
 * отражать ОС (обратная связь, review F1).
 */
function themeForBackend(): boolean | null {
  const choice = getThemeChoice()
  if (choice === 'system') return null
  return choice === 'dark'
}

/** Синхронизирует настройку стекла и тему с Rust-стороной. */
export async function syncGlassWithBackend(enabled: boolean): Promise<void> {
  try {
    await invoke('set_dark_theme', { dark: themeForBackend() })
    await invoke('set_glass_enabled', { enabled })
  } catch (e) {
    console.error('Не удалось применить настройку стекла:', e)
  }
}

/** Сообщает Rust о смене темы (тон Mica/рамка окна). */
export async function notifyThemeChanged(): Promise<void> {
  try {
    await invoke('set_dark_theme', { dark: themeForBackend() })
  } catch (e) {
    console.error('Не удалось синхронизировать тему окна:', e)
  }
}

/**
 * Подписка на фактический статус эффекта: Rust сообщает, применился ли он.
 * Управляет классом native-glass (прозрачный CSS-фон под эффект).
 * Возвращает функцию отписки.
 */
export async function watchGlassStatus(): Promise<() => void> {
  const applyClass = (ok: boolean) => {
    document.documentElement.classList.toggle('native-glass', ok)
  }
  // Сначала подписываемся, потом читаем статус: если событие придёт между
  // подпиской и чтением, listener его не пропустит, а повторное чтение
  // просто перезапишет значение (идемпотентно). Обратный порядок оставлял
  // окно, в котором glass-status терялся и класс залипал (review N1).
  const unlisten = await listen<boolean>('glass-status', (event) => {
    applyClass(event.payload)
  })
  try {
    applyClass(await invoke<boolean>('get_glass_status'))
  } catch {
    applyClass(false)
  }
  return unlisten
}
