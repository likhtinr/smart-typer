// Шрифт интерфейса: выбор из предустановленных гарнитур (PLAN.md 4.3).
// Хранится в localStorage, применяется ко всем окнам (main/picker/ask)
// через CSS-переменную --app-font (см. styles.css). Паттерн — как accent.ts.
//
// Все гарнитуры — вариативные шрифты @fontsource-variable (один woff2 на
// подмножество покрывает веса 200–1000): кириллица + латиница подгружаются
// браузером по unicode-range автоматически.

export interface FontPreset {
  id: string;
  name: string;
  /** CSS font-family (значение --app-font) */
  css: string;
  /** Дефолтная гарнитура — в меню помечается локализованным суффиксом
   * («по умолчанию» / «default»), см. fontLabel в Toolbar.vue. */
  isDefault?: boolean;
}

// Inter — дефолт и fallback; JetBrains Mono для кода не трогает.
export const FONT_PRESETS: FontPreset[] = [
  { id: 'inter', name: 'Inter', css: "'Inter', 'Segoe UI', system-ui, -apple-system, sans-serif", isDefault: true },
  { id: 'mulish', name: 'Mulish', css: "'Mulish Variable', 'Inter', system-ui, sans-serif" },
  { id: 'manrope', name: 'Manrope', css: "'Manrope Variable', 'Inter', system-ui, sans-serif" },
  { id: 'golos', name: 'Golos Text', css: "'Golos Text Variable', 'Inter', system-ui, sans-serif" },
  { id: 'onest', name: 'Onest', css: "'Onest Variable', 'Inter', system-ui, sans-serif" },
];

const STORAGE_KEY = 'app-font'

export function getStoredFont(): FontPreset {
  const id = localStorage.getItem(STORAGE_KEY)
  return FONT_PRESETS.find(f => f.id === id) ?? FONT_PRESETS[0]
}

export function applyFont(font: FontPreset) {
  document.documentElement.style.setProperty('--app-font', font.css)
}

export function setFont(font: FontPreset) {
  applyFont(font)
  localStorage.setItem(STORAGE_KEY, font.id)
}
