// Каркас i18n (IDEAS.md §3 «Локализация»): vue-i18n, ru/en, композиционный
// режим (legacy: false). Локаль хранится в localStorage `app-locale` и
// применяется ко всем окнам (main/picker/ask) — паттерн accent.ts/font.ts:
// - каждое окно читает локаль из localStorage при старте (main.ts);
// - смена языка в главном окне рассылается существующим событием
//   `appearance-changed` (main.ts перечитывает и применяет).
//
// fallback — русский: исходный язык приложения, ни одна строка не должна
// «пропасть» при неполном en.

import { createI18n } from 'vue-i18n'
import ru from './ru'
import en from './en'

export type AppLocale = 'ru' | 'en'

export const LOCALES: Array<{ id: AppLocale; label: string }> = [
  { id: 'ru', label: 'Русский' },
  { id: 'en', label: 'English' },
]

const STORAGE_KEY = 'app-locale'

export function getStoredLocale(): AppLocale {
  return localStorage.getItem(STORAGE_KEY) === 'en' ? 'en' : 'ru'
}

export function setStoredLocale(locale: AppLocale) {
  localStorage.setItem(STORAGE_KEY, locale)
}

/** Русская плюрализация (one/few/many) — vue-i18n по умолчанию знает только
 * две формы; без этого правила «21 пара» выводилось бы как «пар». */
function ruPlural(n: number): number {
  const mod10 = n % 10
  const mod100 = n % 100
  if (mod10 === 1 && mod100 !== 11) return 0
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return 1
  return 2
}

export const i18n = createI18n({
  legacy: false,
  locale: getStoredLocale(),
  fallbackLocale: 'ru',
  messages: { ru, en },
  // ВНИМАНИЕ: в composition-режиме (legacy: false) ключ — pluralRules
  // (ComposerOptions); legacy-имя pluralizationRules здесь молча игнорируется
  // (review F1: без этого «1 пары», «2 пар» вместо «пара/пары/пар»)
  pluralRules: { ru: ruPlural },
})

/** Применить сохранённую локаль (main.ts: старт любого окна и событие
 * appearance-changed). */
export function applyStoredLocale() {
  i18n.global.locale.value = getStoredLocale()
}

/** Переключить язык: запись в localStorage + применение + <html lang>. */
export function setLocale(locale: AppLocale) {
  setStoredLocale(locale)
  applyStoredLocale()
  document.documentElement.setAttribute('lang', locale)
}

/** Синхронизация lang у окна picker/ask без записи в localStorage. */
export function applyLocaleAttr() {
  document.documentElement.setAttribute('lang', getStoredLocale())
}
