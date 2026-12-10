<template>
  <Transition name="modal-fade">
    <div v-if="isOpen" class="modal-overlay" @click.self="close">
      <Transition name="modal-scale" appear>
        <div class="modal-content">
          <div class="modal-header">
            <h3>{{ t('vars.title') }}</h3>
            <button class="close-btn" @click="close" :title="t('common.closeEsc')">✕</button>
          </div>

          <div class="modal-desc">
            <!-- Литералы токенов — в слотах i18n-t: «{{…» в тексте сообщения
                 парсился бы как интерполяция vue-i18n -->
            <i18n-t keypath="vars.desc" tag="span">
              <template #nameToken><code class="mono">{{ NAME_TOKEN }}</code></template>
              <template #dateToken><code class="mono">{{ DATE_TOKEN }}</code></template>
              <template #counterToken><code class="mono">{{ COUNTER_TOKEN }}</code></template>
            </i18n-t>
          </div>

          <!-- Добавление новой переменной -->
          <div class="add-row">
            <input
              v-model="newName"
              type="text"
              class="add-name mono"
              :placeholder="t('vars.namePlaceholder')"
              maxlength="100"
              @keyup.enter="focusValue"
            />
            <span class="arrow">→</span>
            <input
              ref="valueInput"
              v-model="newValue"
              type="text"
              class="add-value"
              :placeholder="t('vars.valuePlaceholder')"
              maxlength="2000"
              @keyup.enter="addVar"
            />
            <button class="add-btn" @click="addVar" :disabled="!canAdd">{{ t('common.add') }}</button>
          </div>
          <div class="add-hint" :class="{ error: addError }" v-if="addHint">{{ addHint }}</div>

          <!-- Список переменных -->
          <div class="vars-list">
            <div class="vars-head">
              <span class="col-on" :title="t('vars.enabledTitle')"></span>
              <span class="col-name">{{ t('vars.colName') }}</span>
              <span class="col-value">{{ t('vars.colValue') }}</span>
              <span class="col-del"></span>
            </div>

            <div v-for="v in store.userVars" :key="v.id" class="var-row" :class="{ invalid: isInvalid(v), off: !v.enabled }">
              <input v-model="v.enabled" type="checkbox" class="var-on" :title="t('vars.toggleTitle')" />
              <input
                v-model="v.name"
                type="text"
                class="var-input mono col-name"
                maxlength="100"
                :placeholder="isDuplicate(v) ? t('vars.dupPlaceholder') : t('vars.namePlaceholder')"
              />
              <input
                v-model="v.value"
                type="text"
                class="var-input col-value"
                maxlength="2000"
                :placeholder="t('vars.valueLower')"
              />
              <button class="del-btn" @click="removeVar(v)" :title="t('vars.deleteTitle')">
                <svg viewBox="0 0 24 24" width="15" height="15" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
                  <line x1="18" y1="6" x2="6" y2="18"></line>
                  <line x1="6" y1="6" x2="18" y2="18"></line>
                </svg>
              </button>
            </div>

            <div v-if="store.userVars.length === 0" class="vars-empty">
              <div>{{ t('vars.emptyText', { sample: sampleVarName }) }}</div>
              <!-- Пустое состояние: пример переменной одним кликом (IDEAS.md §3) -->
              <button class="sample-btn" @click="loadSampleVar">{{ t('sidebar.loadSample') }}</button>
            </div>
          </div>

          <!-- Предупреждение: невалидные строки не сохраняются на бэкенд -->
          <div v-if="invalidCount > 0" class="invalid-banner">
            {{ t('vars.invalidBanner', { count: invalidCount }) }} {{ t('vars.invalidRules') }}
          </div>

          <!-- Предпросмотр: раскрывает Rust (токены, переменные, счётчики без инкремента) -->
          <div class="preview-section">
            <div class="preview-row">
              <input
                v-model="previewSrc"
                type="text"
                class="preview-input"
                v-bind:placeholder="previewPlaceholder"
                @keyup.enter="runPreview"
              />
              <button class="preview-btn" @click="runPreview" :disabled="!previewSrc.trim()">{{ t('vars.previewBtn') }}</button>
            </div>
            <div v-if="previewOut !== null" class="preview-out">{{ previewOut }}</div>
          </div>

          <!-- Справка: встроенные токены (read-only) -->
          <div class="builtin-section">
            <div class="builtin-header" @click="showBuiltin = !showBuiltin">
              <span class="builtin-toggle">{{ showBuiltin ? '▾' : '▸' }}</span>
              {{ t('vars.builtinHeader') }}
            </div>
            <Transition name="modal-fade">
              <div v-if="showBuiltin" class="builtin-body anim-slide-up">
                <div v-for="item in BUILTIN_HELP" :key="item.code" class="builtin-item">
                  <code class="mono">{{ item.code }}</code>
                  <span>{{ item.desc }}</span>
                </div>
              </div>
            </Transition>
          </div>
        </div>
      </Transition>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { useI18n } from 'vue-i18n'
import { store, type UserVar } from '../store'
import { builtinTokenHelp } from '../tokens'
import { toast } from '../toast'
import { flushVars } from '../persistence'
import { sampleVar } from '../samples'

const props = defineProps<{ isOpen: boolean }>()
const emit = defineEmits(['close'])

const { t } = useI18n()

const close = () => emit('close')

const newName = ref('')
const newValue = ref('')
const addHint = ref('')
const addError = ref(false)
const valueInput = ref<HTMLInputElement | null>(null)

// Справка по встроенным токенам — общий модуль src/tokens.ts (review F7),
// описания локализованы и пересчитываются при смене языка
const BUILTIN_HELP = computed(() => builtinTokenHelp(t))

// Литералы токенов для описания (в сообщение vars.desc подставляются слотами
// i18n-t: «{{…» внутри сообщения парсился бы как интерполяция vue-i18n)
const DATE_TOKEN = '{{date}}'
const COUNTER_TOKEN = '{{counter}}'
const NAME_TOKEN = computed(() => '{{' + t('vars.namePlaceholder') + '}}')

// Имя примера переменной для пустого состояния (локализовано)
const sampleVarName = computed(() => sampleVar().name)

/** Пустой список: добавить пример переменной одним кликом. */
function loadSampleVar() {
  const sv = sampleVar()
  if (store.userVars.some((o: UserVar) => o.name.trim().toLowerCase() === sv.name.toLowerCase())) return
  store.userVars.push(sv)
  toast(t('toasts.varAdded', { name: sv.name }), 'success')
}

// Имена встроенных токенов: переменная с таким именем никогда не сработает
// (встроенный токен матчится раньше) — запрещаем в UI.
// Зеркалит is_builtin_token_name в Rust (sync_vars отклоняет те же имена).
const BUILTIN_NAMES = new Set([
  'date', 'time', 'datetime', 'weekday', 'clipboard', 'cursor', 'counter', 'uuid',
  'year', 'month', 'day', 'timestamp', 'newline', 'user',
])
const BUILTIN_PREFIXES = ['date:', 'time:', 'date+', 'date-', 'counter:', 'random:', 'ask:', 'env:']

const canAdd = computed(() => newName.value.trim().length > 0 && newValue.value.trim().length > 0)

// Справка по встроенным токенам сворачивается (по умолчанию скрыта)
const showBuiltin = ref(false)

function isBuiltinName(name: string): boolean {
  const t = name.trim().toLowerCase()
  return BUILTIN_NAMES.has(t) || BUILTIN_PREFIXES.some(p => t.startsWith(p))
}

/** Имя конфликтует с встроенным токеном или содержит закрывающий «}}» */
function isBadName(v: UserVar): boolean {
  const name = v.name.trim()
  return name === '' || isBuiltinName(name) || name.includes('}}') || name.includes('{{')
}

function isDuplicate(v: UserVar): boolean {
  const key = v.name.trim().toLowerCase()
  if (!key) return false
  return store.userVars.some((o: UserVar) => o.id !== v.id && o.name.trim().toLowerCase() === key)
}

function isInvalid(v: UserVar): boolean {
  return isBadName(v) || isDuplicate(v)
}

// Число невалидных строк: бэкенд отклоняет такой список целиком
// (sync_vars — Err), автосохранение не сработает до исправления
const invalidCount = computed(() => store.userVars.filter(isInvalid).length)

function nameProblem(v: UserVar): string | null {
  const name = v.name.trim()
  if (!name) return t('vars.nameEmpty')
  if (name.includes('{{') || name.includes('}}')) return t('vars.nameBraces')
  if (isBuiltinName(name)) return t('vars.nameBuiltin', { name })
  if (isDuplicate(v)) return t('vars.nameDuplicate', { name })
  return null
}

function focusValue() {
  valueInput.value?.focus()
}

function addVar() {
  const name = newName.value.trim()
  const value = newValue.value.trim()
  if (!name || !value) return

  const candidate: UserVar = { id: '', name, value, enabled: true }
  const problem = nameProblem({ ...candidate, id: '__new__' })
  if (problem) {
    addHint.value = problem
    addError.value = true
    return
  }

  store.userVars.push({ id: crypto.randomUUID(), name, value, enabled: true })
  newName.value = ''
  newValue.value = ''
  addHint.value = ''
  addError.value = false
  // Подтверждение — тостом вместо статус-текста (IDEAS.md quick win №4)
  toast(t('toasts.varAdded', { name }), 'success')
  focusValue()
}

// Удаление обратимо — снакбар «Отменить» (IDEAS.md §3): копия возвращается
// на прежнюю позицию списка
function removeVar(v: UserVar) {
  const index = store.userVars.findIndex((o: UserVar) => o.id === v.id)
  if (index === -1) return
  const backup = { ...v }
  store.userVars.splice(index, 1)
  toast(t('toasts.varDeleted', { name: v.name.trim() }), 'info', undefined, {
    actionLabel: t('common.undo'),
    onAction: () => {
      const at = Math.min(index, store.userVars.length)
      store.userVars.splice(at, 0, backup)
    },
  })
}

// --- Предпросмотр (Rust expand_preview: счётчики не инкрементируются) ---
const previewSrc = ref('')
const previewOut = ref<string | null>(null)
// В computed, а не в константе: литерал «{{…» в HTML парсился бы
// как Vue-интерполяция; сообщение следует за языком интерфейса
const previewPlaceholder = computed(() => t('vars.previewPlaceholder'))

async function runPreview() {
  if (!previewSrc.value.trim()) return
  try {
    let prefix = ''
    if (invalidCount.value > 0) {
      // sync_vars отклонит список с невалидными именами — предпросмотр
      // показываем по последнему сохранённому состоянию
      prefix = t('vars.previewWarn', { count: invalidCount.value }) + '\n'
    } else {
      // Сначала фиксируем текущие правки переменных в Rust (watch автосохранения
      // асинхронный), чтобы предпросмотр видел актуальные значения
      await flushVars()
    }
    const result = await invoke<string>('expand_preview', { text: previewSrc.value })
    previewOut.value = prefix + result
  } catch (e) {
    previewOut.value = t('vars.previewError', { error: String(e) })
  }
}

// Esc закрывает окно, пока оно открыто
function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && props.isOpen) close()
}
onMounted(() => window.addEventListener('keydown', onKeydown))
onUnmounted(() => window.removeEventListener('keydown', onKeydown))

// Сброс состояния формы при каждом открытии
watch(() => props.isOpen, (open) => {
  if (open) {
    newName.value = ''
    newValue.value = ''
    addHint.value = ''
    addError.value = false
    previewSrc.value = ''
    previewOut.value = null
  }
})
</script>

<style scoped lang="scss">
.modal-overlay {
  position: fixed;
  inset: 0;
  background-color: rgba(0, 0, 0, 0.4);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 1000;
  backdrop-filter: blur(2px);
}

.modal-content {
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 12px;
  width: 680px;
  max-width: calc(100vw - 48px);
  max-height: calc(100vh - 64px);
  display: flex;
  flex-direction: column;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.25);
  overflow: hidden;
}

.modal-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-4) 20px var(--sp-3);
  border-bottom: 1px solid var(--border);

  h3 { font-size: 15px; font-weight: 600; color: var(--text-main); }
}

.close-btn {
  background: transparent;
  border: none;
  color: var(--text-muted);
  cursor: pointer;
  font-size: 13px;
  padding: 4px 8px;
  border-radius: var(--radius-sm);

  &:hover { background-color: var(--hover-bg); color: var(--text-main); }
}

.modal-desc {
  padding: var(--sp-3) 20px 0;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-muted);

  code {
    padding: 1px 4px;
    border-radius: var(--radius-sm);
    background-color: var(--accent-soft);
    color: var(--accent);
    font-size: 11px;
  }
}

.add-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: var(--sp-3) 20px var(--sp-1);

  input {
    padding: 8px 10px;
    border: 1px solid var(--input-border);
    border-radius: var(--radius-md);
    font-size: 13px;
    outline: none;
    background-color: var(--input-bg);
    color: var(--text-main);
    min-width: 0;

    &:focus { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent-soft); }
  }
  .add-name { flex: 1; }
  .add-value { flex: 1.6; }
}

.arrow { color: var(--text-muted); flex-shrink: 0; }

.add-btn {
  flex-shrink: 0;
  padding: 8px 14px;
  font-size: 13px;
  border: none;
  border-radius: var(--radius-md);
  background-color: var(--accent);
  color: var(--accent-contrast);
  cursor: pointer;

  &:hover:not(:disabled) { background-color: var(--accent-hover); }
  &:disabled { opacity: 0.4; cursor: not-allowed; }
}

.add-hint {
  padding: var(--sp-1) 20px 0;
  font-size: 11px;
  color: var(--text-muted);
  min-height: 16px;
  &.error { color: #d13438; }
}

.vars-list {
  flex: 1;
  overflow-y: auto;
  padding: var(--sp-3) 20px var(--sp-2);
  min-height: 80px;
}

.vars-head {
  display: grid;
  /* 4 колонки = 4 ребёнка в ряду (чекбокс, имя, значение, удалить).
     Раньше было 5 колонок — поле значения попадало в узкую 20px. */
  grid-template-columns: 24px 1fr 1.6fr 28px;
  gap: 8px;
  align-items: center;
  font-size: 10px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.5px;
  color: var(--text-muted);
  padding: 4px 0 6px;
  border-bottom: 1px solid var(--border);
  position: sticky;
  top: 0;
  background-color: var(--bg-panel);
}

.var-row {
  display: grid;
  grid-template-columns: 24px 1fr 1.6fr 28px;
  gap: 8px;
  align-items: center;
  padding: 5px 0;
  border-bottom: 1px solid var(--border);

  &.off { opacity: 0.5; }
  &.invalid .var-input {
    border-color: #d13438;
    background-color: rgba(209, 52, 56, 0.05);
  }
}

.var-on { width: 14px; height: 14px; accent-color: var(--accent); cursor: pointer; }

.var-input {
  padding: 6px 8px;
  border: 1px solid var(--input-border);
  border-radius: var(--radius-sm);
  font-size: 12px;
  outline: none;
  width: 100%;
  background-color: var(--input-bg);
  color: var(--text-main);

  &:focus { border-color: var(--accent); }
}

.del-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  padding: 0;
  background: transparent;
  border: none;
  color: var(--text-muted);
  border-radius: var(--radius-sm);
  cursor: pointer;

  &:hover { background-color: rgba(209, 52, 56, 0.1); color: #d13438; }
}

.vars-empty {
  padding: var(--sp-5) 0;
  text-align: center;
  font-size: 13px;
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;

  code {
    padding: 1px 4px;
    border-radius: var(--radius-sm);
    background-color: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
  }
}

/* Кнопка «Загрузить пример» в пустом состоянии */
.sample-btn {
  padding: 6px 14px;
  border: 1px solid var(--accent);
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--accent);
  font-size: 12px;
  cursor: pointer;

  &:hover { background-color: var(--accent); color: var(--accent-contrast); }
}

.preview-section {
  padding: var(--sp-3) 20px;
  border-top: 1px solid var(--border);
}

.preview-row {
  display: flex;
  gap: 8px;

  .preview-input {
    flex: 1;
    padding: 7px 10px;
    border: 1px solid var(--input-border);
    border-radius: var(--radius-md);
    font-size: 12px;
    outline: none;
    background-color: var(--input-bg);
    color: var(--text-main);

    &:focus { border-color: var(--accent); }
  }
}

.preview-btn {
  flex-shrink: 0;
  padding: 7px 14px;
  font-size: 12px;
  border: none;
  border-radius: var(--radius-md);
  background-color: var(--accent);
  color: var(--accent-contrast);
  cursor: pointer;

  &:hover:not(:disabled) { background-color: var(--accent-hover); }
  &:disabled { opacity: 0.4; cursor: not-allowed; }
}

.preview-out {
  margin-top: 8px;
  padding: 8px 10px;
  border: 1px dashed var(--input-border);
  border-radius: var(--radius-md);
  font-size: 12px;
  color: var(--text-main);
  white-space: pre-wrap;
  word-break: break-word;
}

.invalid-banner {
  margin: 8px 20px 0;
  padding: 8px 10px;
  border: 1px solid #d13438;
  border-radius: var(--radius-md);
  background-color: rgba(209, 52, 56, 0.06);
  font-size: 11px;
  line-height: 1.5;
  color: #d13438;
}

.builtin-section {
  border-top: 1px solid var(--border);
}

.builtin-header {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: var(--sp-3) 20px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-main);
  cursor: pointer;
  user-select: none;

  &:hover { background-color: var(--hover-bg); }
}

.builtin-toggle { color: var(--text-muted); width: 12px; }

.builtin-body {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: var(--sp-1) 20px var(--sp-3);
  max-height: 220px;
  overflow-y: auto;
}

.builtin-item {
  display: flex;
  align-items: baseline;
  gap: 12px;
  font-size: 11px;
  color: var(--text-muted);

  code {
    flex-shrink: 0;
    min-width: 210px;
    padding: 2px 8px;
    font-size: 11px;
    border-radius: var(--radius-sm);
    background-color: var(--accent-soft);
    color: var(--accent);
  }
}

/* Предупреждение об имени встроенного токена показывается через placeholder —
   отдельные подсказки у строк не выводим, чтобы не раздувать список */
</style>
