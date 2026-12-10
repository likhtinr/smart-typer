<template>
  <div class="toolbar-content" @click.stop>
    <div class="menu-bar">
      <div class="menu-item" @click="toggleMenu('file')">{{ t('menu.file') }}
        <!-- @click.stop: клики внутри меню не должны всплывать до .menu-item
             и повторно вызывать toggleMenu (иначе поле хоткея не получает фокус) -->
        <div class="dropdown anim-slide-up" v-show="activeMenu === 'file'" @click.stop>
          <div class="dropdown-item" @click="togglePauseItem">
            {{ store.isPaused ? t('menu.resume') : t('menu.pause') }}
          </div>
          <div class="dropdown-item" @click="openPicker">{{ t('menu.pickerPanel') }}</div>

          <div class="dropdown-divider"></div>
          <div v-for="action in fileActions" :key="action" class="dropdown-item" @click="activeMenu=null;dataPanel?.open(action)">{{ t('data.'+action) }}…</div>

          <div class="dropdown-divider"></div>
          <div class="dropdown-item" @click="hideWindow">{{ t('menu.hideToTray') }}</div>
        </div>
      </div>

      <div class="menu-item" @click="toggleMenu('edit')">{{ t('menu.edit') }}
        <div class="dropdown anim-slide-up" v-show="activeMenu === 'edit'" @click.stop>
          <div class="dropdown-item" @click="openTypoDict">
            {{ t('menu.typoDict') }} ({{ typoCount }})
          </div>
          <div class="dropdown-item" @click="openVariables">
            {{ t('menu.variables') }}
          </div>
          <div class="dropdown-hint">{{ t('menu.editHint') }}</div>
        </div>
      </div>

      <div class="menu-item" @click="toggleMenu('view')">{{ t('menu.view') }}
        <div class="dropdown anim-slide-up" v-show="activeMenu === 'view'" @click.stop>
          <div class="dropdown-header">{{ t('menu.themeHeader') }}</div>
          <div class="dropdown-item" @click="setTheme('light')">{{ t('menu.themeLight') }} <span v-if="store.theme==='light'">✓</span></div>
          <div class="dropdown-item" @click="setTheme('dark')">{{ t('menu.themeDark') }} <span v-if="store.theme==='dark'">✓</span></div>
          <div class="dropdown-item" @click="setTheme('system')">{{ t('menu.themeSystem') }} <span v-if="store.theme==='system'">✓</span></div>

          <div class="dropdown-divider"></div>
          <div class="dropdown-item toggle-row" @click="toggleGlass">
            <span>{{ t('menu.glass') }}</span>
            <span class="toggle-switch" :class="{ on: glassEnabled }"><span class="toggle-knob"></span></span>
          </div>

          <div class="dropdown-divider"></div>
          <div class="dropdown-header">{{ t('menu.fontHeader') }}</div>
          <div class="dropdown-item" v-for="f in FONT_PRESETS" :key="f.id" @click="chooseFont(f)">
            <span :style="{ fontFamily: f.css }">{{ fontLabel(f) }}</span>
            <span v-if="currentFont.id === f.id">✓</span>
          </div>

          <div class="dropdown-divider"></div>
          <div class="dropdown-header">{{ t('menu.languageHeader') }}</div>
          <div class="dropdown-item" v-for="l in LOCALES" :key="l.id" @click="chooseLocale(l.id)">
            <span>{{ l.label }}</span>
            <span v-if="currentLocale === l.id">✓</span>
          </div>

          <div class="dropdown-divider"></div>
          <div class="dropdown-header">{{ t('menu.accentHeader') }}</div>
          <div class="accent-row">
            <button
                v-for="preset in ACCENT_PRESETS"
                :key="preset.value"
                class="accent-swatch"
                :class="{ active: currentAccent === preset.value }"
                :style="{ backgroundColor: preset.value }"
                :title="t(preset.nameKey)"
                @click="chooseAccent(preset.value)"
            ></button>
            <label class="accent-custom" :title="t('menu.accentCustom')">
              <input type="color" :value="currentAccent" @input="onCustomAccent" />
              <span class="custom-ring"></span>
            </label>
          </div>
        </div>
      </div>

      <div class="menu-item" @click="openStats">{{ t('menu.stats') }}</div>

      <div class="menu-item" @click="toggleMenu('settings')">{{ t('menu.settings') }}
        <div class="dropdown anim-slide-up" v-show="activeMenu === 'settings'" @click.stop>
          <div class="dropdown-item" @click="activeMenu=null;settingsOpen.value=true">{{ t('guard.title') }}…</div>
          <div class="dropdown-item" @click="activeMenu=null;dataPanel?.open('privacy')">{{ t('data.privacy') }}…</div>
          <div class="dropdown-header">{{ t('toolbar.pickerHotkeyHeader') }}</div>
          <div class="hotkey-row">
            <input
                type="text"
                :value="hotkeyInput"
                placeholder="Ctrl+Alt+Space"
                readonly
                :class="{ recording: hotkeyRecording }"
                @keydown.prevent="onHotkeyKeydown"
                @focus="startHotkeyRecording"
                @blur="stopHotkeyRecording"
            />
            <button class="hotkey-save" @click="saveHotkey">{{ t('common.ok') }}</button>
          </div>
          <div class="hotkey-hint">
            {{ hotkeyMessage || (hotkeyRecording ? t('toolbar.recordPicker') : t('toolbar.pickerIdle')) }}
          </div>

          <div class="dropdown-divider"></div>
          <div class="dropdown-header">{{ t('toolbar.pauseHotkeyHeader') }}</div>
          <div class="hotkey-row">
            <input
                type="text"
                :value="pauseHotkeyInput || t('toolbar.notAssigned')"
                :placeholder="t('toolbar.notAssigned')"
                readonly
                :class="{ recording: pauseRecording }"
                @keydown.prevent="onPauseKeydown"
                @focus="startPauseRecording"
                @blur="stopPauseRecording"
            />
            <button class="hotkey-save" :title="t('toolbar.clearPauseTitle')" @click="clearPauseHotkey">✕</button>
          </div>
          <div class="hotkey-hint">
            {{ pauseMessage || (pauseRecording ? t('toolbar.recordPause') : t('toolbar.pauseIdle')) }}
          </div>

          <div class="dropdown-divider"></div>
          <div class="dropdown-item" @click="openOnboarding">{{ t('menu.onboarding') }}</div>
          <div class="dropdown-item" @click="openUpdateModal">{{ t('menu.checkUpdates') }}</div>
        </div>
      </div>
    </div>

    <div class="actions">
      <span class="action-btn" @click="store.addShortcut()">{{ t('toolbar.newShortcut') }}</span>

      <span
          class="action-btn"
          v-if="store.activeShortcut && !store.activeShortcut.isDeleted"
          :title="t('toolbar.duplicateTitle')"
          @click="store.duplicateShortcut()"
      >
        {{ t('toolbar.duplicate') }}
      </span>

      <span
          class="action-btn text-danger"
          v-if="store.activeShortcut && !store.activeShortcut.isDeleted"
          @click="deleteActiveShortcut"
      >
        {{ t('toolbar.delete') }}
      </span>
    </div>

    <DataSettings ref="dataPanel" />
    <UpdateModal :isOpen="showUpdateModal" @close="showUpdateModal = false" />
    <StatsModal :isOpen="showStatsModal" @close="showStatsModal = false" />
    <TypoDictModal :isOpen="showTypoDict" @close="showTypoDict = false" />
    <VariablesModal :isOpen="showVariables" @close="showVariables = false" />
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { emit as tauriEmit } from '@tauri-apps/api/event'
import { store } from '../store'
import { settingsOpen } from '../guard'
import DataSettings from './DataSettings.vue'
import { invoke } from '@tauri-apps/api/core'
import { ACCENT_PRESETS, setAccent, getStoredAccent } from '../accent'
import { FONT_PRESETS, setFont, getStoredFont, type FontPreset } from '../font'
import { isGlassEnabled, setGlassEnabled, syncGlassWithBackend } from '../glass'
import { getStoredHotkey, getStoredPauseHotkey, registerHotkey, registerPauseHotkey } from '../hotkey'
import { toast } from '../toast'
import { sendRuleToTrash } from '../ruleActions'
import { LOCALES, setLocale, getStoredLocale, type AppLocale } from '../i18n'
import UpdateModal from './UpdateModal.vue'
import StatsModal from './StatsModal.vue'
import TypoDictModal from './TypoDictModal.vue'
import VariablesModal from './VariablesModal.vue'

const emit = defineEmits(['open-onboarding'])
const { t } = useI18n()

const activeMenu = ref<string | null>(null)
const fileActions=['share','merge','backup','restore'] as const
const dataPanel=ref<InstanceType<typeof DataSettings>>()
const showUpdateModal = ref(false)
const showStatsModal = ref(false)
const showTypoDict = ref(false)
const showVariables = ref(false)

// Словарь опечаток: количество пар считается по реальным правилам,
// а не по встроенному списку (словарь редактируемый)
const typoCount = computed(() => store.typoRules.length)

// Язык интерфейса: переключение мгновенное, picker/ask обновляются
// через appearance-changed (main.ts перечитывает localStorage)
const currentLocale = ref<AppLocale>(getStoredLocale())
const chooseLocale = (l: AppLocale) => {
  setLocale(l)
  currentLocale.value = l
  tauriEmit('appearance-changed').catch(() => {})
}

// Метка гарнитуры в меню: имя + локализованный суффикс у дефолтной
const fontLabel = (f: FontPreset) =>
  f.isDefault ? `${f.name} (${t('menu.fontDefault')})` : f.name

// Акцентный цвет
const currentAccent = ref(getStoredAccent())
const chooseAccent = (hex: string) => {
  setAccent(hex)
  currentAccent.value = hex
  // Уведомляем остальные окна (picker/ask) о смене акцента
  tauriEmit('appearance-changed').catch(() => {})
}
const onCustomAccent = (e: Event) => {
  const value = (e.target as HTMLInputElement).value
  chooseAccent(value)
}

// Шрифт интерфейса (PLAN.md 4.3): применение мгновенное, picker/ask
// обновляются через appearance-changed (читают localStorage в main.ts)
const currentFont = ref(getStoredFont())
const chooseFont = (font: FontPreset) => {
  setFont(font)
  currentFont.value = font
  tauriEmit('appearance-changed').catch(() => {})
}

// Эффект стекла (Mica/Acrylic/Vibrancy)
const glassEnabled = ref(isGlassEnabled())
const toggleGlass = () => {
  glassEnabled.value = !glassEnabled.value
  setGlassEnabled(glassEnabled.value)
  syncGlassWithBackend(glassEnabled.value)
}

// Горячая клавиша панели фраз.
// Поле readonly: сочетание «записывается» нажатием клавиш, а не вводом текста —
// ручной ввод ломался на раскладке/регистре и не соответствовал формату
// global-shortcut (Tauri), из-за чего назначение молча не срабатывало.
//
// Строка собирается из e.code: это канонические имена Code (KeyA, Digit1,
// Space, ArrowUp, F5…), которые парсер global-hotkey принимает напрямую.
// Модификаторы — Ctrl/Alt/Shift/Super (Win); «Meta» парсер НЕ знает, поэтому
// для клавиши Win используется Super. Порядок: модификаторы до основной клавиши.
const hotkeyInput = ref(getStoredHotkey())
const hotkeyMessage = ref('')
const hotkeyRecording = ref(false)

// e.code основной клавиши -> дружелюбный токен, который parse_key всё равно принимает
function codeToToken(code: string): string {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3)          // KeyA -> A
  if (/^Digit[0-9]$/.test(code)) return code.slice(5)        // Digit1 -> 1
  if (/^Numpad[0-9]$/.test(code)) return 'Num' + code.slice(6) // Numpad1 -> Num1
  switch (code) {
    case 'Space': return 'Space'
    case 'ArrowUp': return 'Up'
    case 'ArrowDown': return 'Down'
    case 'ArrowLeft': return 'Left'
    case 'ArrowRight': return 'Right'
    case 'Escape': return 'Esc'
    case 'Minus': return '-'
    case 'Equal': return '='
    case 'Backquote': return '`'
    case 'Backslash': return '\\'
    case 'BracketLeft': return '['
    case 'BracketRight': return ']'
    case 'Comma': return ','
    case 'Period': return '.'
    case 'Quote': return "'"
    case 'Semicolon': return ';'
    case 'Slash': return '/'
    default: return code // Enter, Tab, F1..F24, NumpadAdd, PageUp… — Code-имена валидны
  }
}

// Голые модификаторы и системные клавиши — сами по себе сочетанием не являются
const MODIFIER_CODES = new Set([
  'ControlLeft', 'ControlRight', 'AltLeft', 'AltRight',
  'ShiftLeft', 'ShiftRight', 'MetaLeft', 'MetaRight',
  'OSLeft', 'OSRight', 'AltGraph',
])

const startHotkeyRecording = () => {
  hotkeyRecording.value = true
  hotkeyMessage.value = ''
}

const stopHotkeyRecording = () => {
  hotkeyRecording.value = false
}

// Собираем сочетание из keydown: модификаторы + основная клавиша в формате Tauri
const onHotkeyKeydown = (e: KeyboardEvent) => {
  if (e.key === 'Escape') {
    // Отмена записи: возвращаем сохранённое значение
    hotkeyInput.value = getStoredHotkey()
    hotkeyMessage.value = ''
    stopHotkeyRecording()
    ;(e.target as HTMLElement).blur()
    return
  }
  if (e.key === 'Enter' && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
    saveHotkey()
    return
  }
  // Нажат только модификатор — ждём основную клавишу
  if (MODIFIER_CODES.has(e.code)) return

  const mods: string[] = []
  if (e.ctrlKey) mods.push('Ctrl')
  if (e.altKey) mods.push('Alt')
  if (e.shiftKey) mods.push('Shift')
  if (e.metaKey) mods.push('Super')

  const keyToken = codeToToken(e.code)
  const isFunctionKey = /^F\d{1,2}$/i.test(keyToken)

  // Требуем хотя бы один модификатор либо функциональную клавишу —
  // иначе глобальный хоткей перехватывал бы обычный ввод (буквы/цифры)
  if (mods.length === 0 && !isFunctionKey) {
    hotkeyMessage.value = t('toolbar.needCombo')
    return
  }

  hotkeyInput.value = [...mods, keyToken].join('+')
  hotkeyMessage.value = ''
  // Сразу применяем, чтобы пользователь видел результат без лишнего клика по OK
  saveHotkey()
}

const saveHotkey = async () => {
  const value = hotkeyInput.value.trim()
  if (!value) {
    hotkeyMessage.value = t('toolbar.pressCombo')
    return
  }
  try {
    await registerHotkey(value)
    // Результат — тостом (IDEAS.md quick win №4); подсказку записи гасим
    hotkeyMessage.value = ''
    toast(t('toasts.pickerHotkey', { value }), 'success')
  } catch (e) {
    // Регистрация не удалась: возвращаем в поле фактически активное сочетание,
    // чтобы оно не расходилось со статус-баром (review W2)
    hotkeyInput.value = getStoredHotkey()
    hotkeyMessage.value = ''
    toast(t('toasts.hotkeyError', { error: String(e) }), 'error')
  }
}

// Горячая клавиша паузы (PLAN.md 2.2): та же механика записи, что у панели
// фраз, но сочетание опционально — кнопка ✕ снимает назначение.
const pauseHotkeyInput = ref(getStoredPauseHotkey())
const pauseMessage = ref('')
const pauseRecording = ref(false)

const startPauseRecording = () => {
  pauseRecording.value = true
  pauseMessage.value = ''
}

const stopPauseRecording = () => {
  pauseRecording.value = false
}

const onPauseKeydown = (e: KeyboardEvent) => {
  if (e.key === 'Escape') {
    pauseHotkeyInput.value = getStoredPauseHotkey()
    pauseMessage.value = ''
    stopPauseRecording()
    ;(e.target as HTMLElement).blur()
    return
  }
  if (MODIFIER_CODES.has(e.code)) return

  const mods: string[] = []
  if (e.ctrlKey) mods.push('Ctrl')
  if (e.altKey) mods.push('Alt')
  if (e.shiftKey) mods.push('Shift')
  if (e.metaKey) mods.push('Super')

  const keyToken = codeToToken(e.code)
  const isFunctionKey = /^F\d{1,2}$/i.test(keyToken)

  if (mods.length === 0 && !isFunctionKey) {
    pauseMessage.value = t('toolbar.needCombo')
    return
  }

  const value = [...mods, keyToken].join('+')
  pauseHotkeyInput.value = value
  pauseMessage.value = ''
  applyPauseHotkey(value)
}

const applyPauseHotkey = async (value: string) => {
  try {
    await registerPauseHotkey(value)
    pauseMessage.value = ''
    toast(t('toasts.pauseHotkey', { value }), 'success')
  } catch (e) {
    pauseHotkeyInput.value = getStoredPauseHotkey()
    pauseMessage.value = ''
    toast(t('toasts.hotkeyError', { error: String(e) }), 'error')
  }
}

const clearPauseHotkey = async () => {
  try {
    await registerPauseHotkey('')
    pauseHotkeyInput.value = ''
    pauseMessage.value = ''
    stopPauseRecording()
    toast(t('toasts.pauseHotkeyCleared'), 'success')
  } catch (e) {
    pauseMessage.value = ''
    toast(t('toasts.hotkeyClearError', { error: String(e) }), 'error')
  }
}

const toggleMenu = (menu: string) => {
  activeMenu.value = activeMenu.value === menu ? null : menu
}

const togglePauseItem = async () => {
  activeMenu.value = null
  await store.togglePause()
}

const setTheme = (theme: 'light' | 'dark' | 'system') => {
  store.theme = theme
  activeMenu.value = null
}

const openUpdateModal = () => {
  showUpdateModal.value = true
  activeMenu.value = null
}

const openStats = () => {
  showStatsModal.value = true
  activeMenu.value = null
}

const openTypoDict = () => {
  showTypoDict.value = true
  activeMenu.value = null
}

const openVariables = () => {
  showVariables.value = true
  activeMenu.value = null
}

// Повторный показ мастера первых шагов (Настройки → Первые шаги…)
const openOnboarding = () => {
  activeMenu.value = null
  emit('open-onboarding')
}

const openPicker = async () => {
  activeMenu.value = null
  try {
    await invoke('open_picker')
  } catch (e) {
    console.error('Не удалось открыть панель фраз:', e)
  }
}

const hideWindow = async () => {
  activeMenu.value = null;
  await invoke('hide_window');
}

// Удаление активного правила — обратимое (правило уходит в корзину):
// вместо confirm() сразу выполняем и предлагаем «Отменить» тостом
// (IDEAS.md §3). Общая реализация — ruleActions.ts (её же использует
// клавиша Delete в сайдбаре).
const deleteActiveShortcut = () => {
  const rule = store.activeShortcut
  if (!rule) return
  sendRuleToTrash(rule)
}

const closeAll = () => activeMenu.value = null
onMounted(() => document.addEventListener('click', closeAll))
onUnmounted(() => document.removeEventListener('click', closeAll))
</script>

<style scoped lang="scss">
.toolbar-content {
  padding: var(--sp-3) var(--sp-4);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  position: relative;
}
.menu-bar {
  display: flex;
  gap: var(--sp-4);
  font-size: 13px;
  color: var(--text-main);
}
.menu-item {
  cursor: pointer;
  position: relative;
  user-select: none;

  &:hover { color: var(--accent); }
  &.disabled { color: var(--text-muted); cursor: default; }
}

.dropdown {
  position: absolute;
  top: 100%;
  left: 0;
  margin-top: 6px;
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  box-shadow: 0 8px 24px rgba(0,0,0,0.14);
  min-width: 200px;
  z-index: 100;
  padding: 4px 0;
  color: var(--text-main);
}
.dropdown-header {
  padding: 6px 12px;
  font-size: 11px;
  color: var(--text-muted);
  text-transform: uppercase;
  border-bottom: 1px solid var(--border);
  margin-bottom: 4px;
}
.dropdown-item {
  padding: 6px 12px;
  display: flex;
  justify-content: space-between;
  transition: background-color var(--t-fast), color var(--t-fast);
  &:hover { background-color: var(--hover-bg); }
}

.dropdown-divider {
  height: 1px;
  background-color: var(--border);
  margin: 4px 0;
}

.dropdown-hint {
  padding: 4px 12px 8px;
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.4;
}

/* Переключатель эффекта стекла */
.toggle-row { align-items: center; }
.toggle-switch {
  position: relative;
  width: 30px;
  height: 16px;
  border-radius: 8px;
  background-color: var(--input-border);
  transition: background-color var(--t-fast);
  flex-shrink: 0;

  &.on { background-color: var(--accent); }
}
.toggle-knob {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 12px;
  height: 12px;
  border-radius: 50%;
  background-color: #fff;
  transition: transform var(--t-fast);
  box-shadow: 0 1px 2px rgba(0,0,0,0.25);
}
.toggle-switch.on .toggle-knob { transform: translateX(14px); }

/* Акцентные свотчи */
.accent-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  padding: 8px 12px;
}
.accent-swatch {
  width: 22px;
  height: 22px;
  border-radius: 50%;
  border: 2px solid transparent;
  cursor: pointer;
  padding: 0;

  &.active {
    border-color: var(--text-main);
    box-shadow: 0 0 0 2px var(--bg-panel) inset;
  }
  &:hover { transform: scale(1.12); }
}
.accent-custom {
  position: relative;
  width: 22px;
  height: 22px;
  border-radius: 50%;
  cursor: pointer;
  overflow: hidden;
  border: 2px dashed var(--border);

  input[type="color"] {
    position: absolute;
    inset: -4px;
    width: 30px;
    height: 30px;
    border: none;
    padding: 0;
    cursor: pointer;
    opacity: 0;
  }
  .custom-ring {
    display: block;
    width: 100%;
    height: 100%;
    background: conic-gradient(#d13438, #e07b00, #107c41, #0078d4, #7c3aed, #d13438);
    border-radius: 50%;
    opacity: 0.75;
  }
}

/* Горячая клавиша */
.hotkey-row {
  display: flex;
  gap: 6px;
  padding: 6px 12px;

  input {
    flex: 1;
    min-width: 0;
    padding: 5px 8px;
    font-size: 12px;
    border: 1px solid var(--input-border);
    border-radius: var(--radius-sm);
    background-color: var(--input-bg);
    color: var(--text-main);
    outline: none;

    &:focus { border-color: var(--accent); }
    &.recording {
      border-color: var(--accent);
      box-shadow: 0 0 0 2px var(--accent-soft);
      cursor: pointer;
    }
  }
}
.hotkey-save {
  padding: 5px 12px;
  font-size: 12px;
  border-radius: var(--radius-sm);
  border: none;
  background-color: var(--accent);
  color: var(--accent-contrast);
  cursor: pointer;

  &:hover { background-color: var(--accent-hover); }
}
.hotkey-hint {
  padding: 2px 12px 8px;
  font-size: 11px;
  color: var(--text-muted);
}

.actions { font-weight: 500; font-size: 13px; display: flex; gap: var(--sp-4); }
.action-btn { cursor: pointer; color: var(--text-main); transition: color var(--t-fast); }
.action-btn:hover { color: var(--accent); }
.text-danger:hover { color: #d13438; }
</style>
