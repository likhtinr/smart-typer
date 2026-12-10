// Акцентный цвет приложения: пресеты + произвольный цвет.
// Хранится в localStorage, применяется ко всем окнам (main/picker/ask).
// Названия пресетов локализуются: nameKey — ключ i18n (accents.*).

export interface AccentPreset {
  nameKey: string;
  value: string;
}

export const ACCENT_PRESETS: AccentPreset[] = [
  { nameKey: 'accents.blue', value: '#0078d4' },
  { nameKey: 'accents.purple', value: '#7c3aed' },
  { nameKey: 'accents.green', value: '#107c41' },
  { nameKey: 'accents.teal', value: '#0e7490' },
  { nameKey: 'accents.red', value: '#d13438' },
  { nameKey: 'accents.orange', value: '#e07b00' },
  { nameKey: 'accents.pink', value: '#db2777' },
  { nameKey: 'accents.graphite', value: '#4b5563' },
]

const STORAGE_KEY = 'app-accent'
const DEFAULT_ACCENT = '#0078d4'

function hexToRgb(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim())
  if (!m) return null
  const n = parseInt(m[1], 16)
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

function darken(hex: string, amount = 0.12): string {
  const rgb = hexToRgb(hex)
  if (!rgb) return hex
  const [r, g, b] = rgb.map(c => Math.max(0, Math.round(c * (1 - amount))))
  return `#${((1 << 24) | (r << 16) | (g << 8) | b).toString(16).slice(1)}`
}

function readableContrast(hex: string): string {
  const rgb = hexToRgb(hex)
  if (!rgb) return '#ffffff'
  // Относительная яркость (формула WCAG)
  const lum = 0.2126 * (rgb[0] / 255) + 0.7152 * (rgb[1] / 255) + 0.0722 * (rgb[2] / 255)
  return lum > 0.6 ? '#202020' : '#ffffff'
}

export function getStoredAccent(): string {
  return localStorage.getItem(STORAGE_KEY) || DEFAULT_ACCENT
}

export function applyAccent(hex: string) {
  const rgb = hexToRgb(hex)
  if (!rgb) return // некорректный цвет игнорируем
  const root = document.documentElement.style
  root.setProperty('--accent', hex)
  root.setProperty('--accent-hover', darken(hex))
  root.setProperty('--accent-soft', `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, 0.12)`)
  root.setProperty('--accent-contrast', readableContrast(hex))
}

export function setAccent(hex: string) {
  applyAccent(hex)
  localStorage.setItem(STORAGE_KEY, hex)
}
