<template>
  <Transition name="modal-fade">
    <div v-if="isOpen" class="modal-overlay" @click.self="close">
      <Transition name="modal-scale" appear>
        <div class="modal-content">
          <div class="modal-header">
            <h3>{{ t('typoDict.title') }}</h3>
            <button class="close-btn" @click="close" :title="t('common.closeEsc')">✕</button>
          </div>

          <div class="modal-desc">
            {{ t('typoDict.desc') }}
          </div>

          <!-- Добавление новой пары -->
          <div class="add-row">
            <input
              v-model="newTypo"
              type="text"
              class="add-typo"
              :placeholder="t('typoDict.typoPlaceholder')"
              maxlength="100"
              @keyup.enter="focusCorrect"
            />
            <span class="arrow">→</span>
            <input
              ref="correctInput"
              v-model="newCorrect"
              type="text"
              class="add-correct"
              :placeholder="t('typoDict.correctPlaceholder')"
              maxlength="100"
              @keyup.enter="addPair"
            />
            <button class="add-btn" @click="addPair" :disabled="!canAdd">{{ t('common.add') }}</button>
          </div>
          <div class="add-hint" :class="{ error: addError }" v-if="addHint">{{ addHint }}</div>

          <!-- Поиск -->
          <div class="search-row">
            <input v-model="query" type="text" :placeholder="t('typoDict.searchPlaceholder')" class="search-input" />
            <span class="pairs-count">{{ filtered.length }} {{ t('typoDict.pairs', filtered.length) }}</span>
          </div>

          <!-- Список пар -->
          <div class="pairs-list">
            <div class="pairs-head">
              <span class="col-typo">{{ t('typoDict.colTypo') }}</span>
              <span class="col-correct">{{ t('typoDict.colCorrect') }}</span>
              <span class="col-del"></span>
            </div>

            <div v-for="pair in filtered" :key="pair.id" class="pair-row" :class="{ invalid: isInvalid(pair) }">
              <input
                v-model="pair.trigger"
                type="text"
                class="pair-input mono"
                maxlength="100"
                :placeholder="isDuplicate(pair) ? t('typoDict.dupPlaceholder') : t('typoDict.typoLower')"
              />
              <span class="arrow">→</span>
              <input
                :value="pair.contents[0]"
                type="text"
                class="pair-input"
                maxlength="100"
                :placeholder="t('typoDict.correctLower')"
                @input="onCorrectInput(pair, $event)"
              />
              <button class="del-btn" @click="removePair(pair)" :title="t('typoDict.deleteTitle')">
                <svg viewBox="0 0 24 24" width="15" height="15" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
                  <line x1="18" y1="6" x2="6" y2="18"></line>
                  <line x1="6" y1="6" x2="18" y2="18"></line>
                </svg>
              </button>
            </div>

            <div v-if="filtered.length === 0" class="pairs-empty">
              <div>{{ query ? t('common.notFound') : t('typoDict.emptyDict') }}</div>
              <!-- Пустой словарь: предложить встроенный набор (IDEAS.md §3) -->
              <button v-if="!query && store.typoRules.length === 0" class="sample-btn" @click="loadBuiltinDict">
                {{ t('typoDict.loadBuiltin') }}
              </button>
            </div>
          </div>
        </div>
      </Transition>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { store, type ShortcutRule } from '../store'
import { toast } from '../toast'
import { TYPO_DICT } from '../typoDict'

const props = defineProps<{ isOpen: boolean }>()
const emit = defineEmits(['close'])

const { t } = useI18n()

const close = () => emit('close')

const query = ref('')
const newTypo = ref('')
const newCorrect = ref('')
const addHint = ref('')
const addError = ref(false)
const correctInput = ref<HTMLInputElement | null>(null)

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  const rules = store.typoRules
  if (!q) return rules
  return rules.filter(
    r => r.trigger.toLowerCase().includes(q) || (r.contents[0] || '').toLowerCase().includes(q)
  )
})

const canAdd = computed(() => newTypo.value.trim().length > 0 && newCorrect.value.trim().length > 0)

function focusCorrect() {
  correctInput.value?.focus()
}

function addPair() {
  const typo = newTypo.value.trim()
  const correct = newCorrect.value.trim()
  if (!typo || !correct) return

  if (store.hasTypoPair(typo)) {
    addHint.value = t('typoDict.exists', { typo })
    addError.value = true
    return
  }

  store.addTypoPair(typo, correct)
  newTypo.value = ''
  newCorrect.value = ''
  addHint.value = ''
  addError.value = false
  // Подтверждение — тостом вместо статус-текста (IDEAS.md quick win №4)
  toast(t('toasts.pairAdded', { typo, correct }), 'success')
  focusCorrect()
}

/** Пустой словарь — предложить встроенный набор (русские опечатки):
 * тот же источник, что и засев при первом запуске (store.seedTypoDictIfNeeded). */
function loadBuiltinDict() {
  const fresh = TYPO_DICT.filter(([typo]) => !store.hasTypoPair(typo))
  if (fresh.length === 0) return
  const added = fresh.map(([typo, correct]) => store.makeTypoRule(typo, correct))
  // Одна мутация — одно автосохранение
  store.shortcuts = [...store.shortcuts, ...added]
  toast(t('typoDict.builtinAdded', { n: added.length }), 'success')
}

// Исправление правит и contents[0] (что вставляется), и description (для отображения)
function onCorrectInput(pair: ShortcutRule, e: Event) {
  const value = (e.target as HTMLInputElement).value
  pair.contents[0] = value
  pair.description = value
}

// Удаление пары обратимо — вместо confirm() снакбар «Отменить» (IDEAS.md §3).
// Копию правила возвращаем на прежнее место в shortcuts.
function removePair(pair: ShortcutRule) {
  const index = store.shortcuts.findIndex((s: ShortcutRule) => s.id === pair.id)
  if (index === -1) return
  const backup = JSON.parse(JSON.stringify(pair)) as ShortcutRule
  store.removeTypoPair(pair.id)
  toast(
    t('toasts.pairDeleted', { typo: pair.trigger, correct: pair.contents[0] ?? '' }),
    'info',
    undefined,
    {
      actionLabel: t('common.undo'),
      onAction: () => {
        // За это время словарь мог измениться — вставляем на прежнюю позицию
        const at = Math.min(index, store.shortcuts.length)
        store.shortcuts.splice(at, 0, backup)
      },
    }
  )
}

// Живая валидация строк: дубликат опечатки или пустые поля — правило
// не сработает (Rust игнорирует пустые триггеры), подсвечиваем строку
function isDuplicate(pair: ShortcutRule): boolean {
  return store.hasTypoPair(pair.trigger, pair.id)
}

function isInvalid(pair: ShortcutRule): boolean {
  return pair.trigger.trim().length === 0
    || (pair.contents[0] || '').trim().length === 0
    || isDuplicate(pair)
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
    query.value = ''
    newTypo.value = ''
    newCorrect.value = ''
    addHint.value = ''
    addError.value = false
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
  width: 620px;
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
  .add-typo { flex: 1; }
  .add-correct { flex: 1.4; }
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

.search-row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: var(--sp-3) 20px var(--sp-2);

  .search-input {
    flex: 1;
    padding: 7px 10px;
    border: 1px solid var(--input-border);
    border-radius: var(--radius-md);
    font-size: 13px;
    outline: none;
    background-color: var(--input-bg);
    color: var(--text-main);

    &:focus { border-color: var(--accent); }
  }
  .pairs-count { font-size: 11px; color: var(--text-muted); flex-shrink: 0; }
}

.pairs-list {
  flex: 1;
  overflow-y: auto;
  padding: 0 20px var(--sp-4);
  min-height: 120px;
}

.pairs-head {
  display: grid;
  grid-template-columns: 1fr 20px 1.4fr 28px;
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

.pair-row {
  display: grid;
  grid-template-columns: 1fr 20px 1.4fr 28px;
  gap: 8px;
  align-items: center;
  padding: 5px 0;
  border-bottom: 1px solid var(--border);

  &.invalid .pair-input {
    border-color: #d13438;
    background-color: rgba(209, 52, 56, 0.05);
  }
}

.pair-input {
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

.pairs-empty {
  padding: var(--sp-6) 0;
  text-align: center;
  font-size: 13px;
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
}

/* Кнопка «Заполнить встроенным словарём» в пустом состоянии */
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
</style>
