<template>
  <Transition name="modal-fade">
    <div v-if="isOpen" class="modal-overlay" @click.self="close">
      <Transition name="modal-scale" appear>
        <div class="wizard anim-pop-in">
          <!-- Шапка: название + счётчик шагов + закрыть -->
          <div class="wizard-header">
            <h3>{{ t('onboarding.title') }}</h3>
            <button class="close-btn" @click="close" :title="t('common.closeEsc')">✕</button>
          </div>

          <!-- Прогресс: точки-шаги -->
          <div class="progress">
            <span
                v-for="i in 3"
                :key="i"
                class="progress-dot"
                :class="{ active: i === step, done: i < step }"
            ></span>
            <span class="progress-label">{{ t('onboarding.stepOf', { current: step, total: 3 }) }}</span>
          </div>

          <!-- ШАГ 1: первое правило -->
          <div v-if="step === 1" class="wizard-body">
            <div class="step-title">{{ t('onboarding.s1Title') }}</div>
            <p class="step-text">{{ t('onboarding.s1Text') }}</p>

            <div class="field">
              <label>{{ t('onboarding.s1Trigger') }}</label>
              <input
                  ref="triggerInput"
                  v-model="draftTrigger"
                  type="text"
                  maxlength="100"
                  class="mono"
                  :class="{ error: triggerError }"
                  @keyup.enter="createRule"
              />
            </div>
            <div class="field">
              <label>{{ t('onboarding.s1Content') }}</label>
              <textarea
                  v-model="draftContent"
                  rows="4"
                  maxlength="5000"
                  @keyup.enter.ctrl="createRule"
              ></textarea>
            </div>
            <div v-if="triggerError" class="field-error">{{ triggerError }}</div>
          </div>

          <!-- ШАГ 2: как это работает -->
          <div v-else-if="step === 2" class="wizard-body">
            <div class="step-title">{{ t('onboarding.s2Title') }}</div>
            <p class="step-text">
              {{ t('onboarding.s2Activation', { example: activationExample }) }}
            </p>
            <p class="step-text">
              <i18n-t keypath="onboarding.s2Tokens" tag="span">
                <template #dateToken><code class="mono token">{{ TOKEN_DATE }}</code></template>
                <template #askToken><code class="mono token">{{ TOKEN_ASK }}</code></template>
                <template #cursorToken><code class="mono token">{{ TOKEN_CURSOR }}</code></template>
              </i18n-t>
            </p>
            <p class="step-text">{{ t('onboarding.s2Pause') }}</p>
          </div>

          <!-- ШАГ 3: панель фраз и трей -->
          <div v-else class="wizard-body">
            <div class="step-title">{{ t('onboarding.s3Title') }}</div>
            <p class="step-text">
              <i18n-t keypath="onboarding.s3Picker" tag="span">
                <template #hotkey><kbd class="mono">{{ pickerHotkey }}</kbd></template>
              </i18n-t>
            </p>
            <p class="step-text">{{ t('onboarding.s3Tray') }}</p>
            <p class="step-text">{{ t('onboarding.s3View') }}</p>
            <p class="step-hint">{{ t('onboarding.reopen') }}</p>
          </div>

          <!-- Подвал: навигация -->
          <div class="wizard-footer">
            <button class="btn-secondary" @click="close">{{ t('common.skip') }}</button>
            <div class="footer-right">
              <button v-if="step > 1" class="btn-secondary" @click="step--">{{ t('common.back') }}</button>
              <button v-if="step < 3" class="btn-primary" @click="nextStep">
                {{ step === 1 ? t('onboarding.s1Create') : t('common.next') }}
              </button>
              <button v-else class="btn-primary" @click="close">{{ t('onboarding.done') }}</button>
            </div>
          </div>
        </div>
      </Transition>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { ref, watch, nextTick, onMounted, onUnmounted, computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { store, type ShortcutRule } from '../store'
import { pickerHotkey } from '../hotkey'
import { sampleRules } from '../samples'

const props = defineProps<{ isOpen: boolean }>()
const emit = defineEmits(['close'])

const { t } = useI18n()

// Литералы токенов в константах: «{{…» внутри шаблона парсился бы как
// Vue-интерполяция (тот же приём, что previewPlaceholder в VariablesModal).
// Метка ask-токена — на языке интерфейса (это пользовательский текст).
const TOKEN_DATE = '{{date}}'
const TOKEN_CURSOR = '{{cursor}}'
const TOKEN_ASK = computed(() => `{{ask:${t('onboarding.askSampleLabel')}}}`)

const step = ref(1)
const draftTrigger = ref('')
const draftContent = ref('')
const triggerError = ref('')
const triggerInput = ref<HTMLInputElement | null>(null)

const close = () => emit('close')

// Пример активации на шаге 2 — по триггеру, созданном на шаге 1
// (или по первому примеру из samples, если правило не создавали)
const activationExample = computed(() => {
  const trig = draftTrigger.value.trim() || sampleRules()[0].trigger
  return `;${trig}`
})

// Предзаполнение черновика примером на языке интерфейса
function prefillDraft() {
  const s = sampleRules()
  draftTrigger.value = s[0].trigger
  draftContent.value = s[0].contents[0]
}

function validateTrigger(): boolean {
  const trig = draftTrigger.value.trim().toLowerCase()
  triggerError.value = ''
  if (!trig) {
    triggerError.value = t('onboarding.triggerEmpty')
    return false
  }
  // Конфликт с существующим правилом (с тем же активатором) — мастер
  // не должен создавать нерабочий дубликат
  const dup = store.shortcuts.some(
    (s: ShortcutRule) =>
      !s.isDeleted &&
      s.activation === ';' &&
      s.trigger.trim().toLowerCase() === trig
  )
  if (dup) {
    triggerError.value = t('onboarding.triggerExists', { trigger: trig })
    return false
  }
  return true
}

/** Шаг 1 «Создать правило»: черновик становится настоящим правилом. */
function createRule() {
  if (!validateTrigger()) return
  // Пустой текст подменять нечему — Rust игнорирует правила с пустыми
  // contents (main.rs): подставляем локализованный пример, чтобы правило
  // из мастера сразу работало (review, minor)
  const content = draftContent.value.trim() || sampleRules()[0].contents[0]
  const rule: ShortcutRule = {
    id: crypto.randomUUID(),
    trigger: draftTrigger.value.trim(),
    description: draftTrigger.value.trim(),
    contents: [content],
    activation: ';',
    delay: 250,
    addSpace: false,
    matchCase: false,
    useEverywhere: true,
    isDeleted: false,
    folderId: null,
  }
  store.shortcuts = [...store.shortcuts, rule]
  store.activeId = rule.id
  step.value = 2
}

function nextStep() {
  if (step.value === 1) {
    createRule()
    return
  }
  step.value++
}

// Сброс при каждом открытии (мастер всегда начинается с шага 1)
watch(() => props.isOpen, async (open) => {
  if (open) {
    step.value = 1
    triggerError.value = ''
    // Черновик предзаполняем только если пользователь ничего не правил
    prefillDraft()
    await nextTick()
    triggerInput.value?.focus()
  }
})

// Esc закрывает мастер, пока он открыт
function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && props.isOpen) close()
}
onMounted(() => window.addEventListener('keydown', onKeydown))
onUnmounted(() => window.removeEventListener('keydown', onKeydown))
</script>

<style scoped lang="scss">
.modal-overlay {
  position: fixed;
  inset: 0;
  background-color: rgba(0, 0, 0, 0.4);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 1500;
  backdrop-filter: blur(2px);
}

.wizard {
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 12px;
  width: 560px;
  max-width: calc(100vw - 48px);
  max-height: calc(100vh - 64px);
  display: flex;
  flex-direction: column;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.25);
  overflow: hidden;
}

.wizard-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-4) var(--sp-5) var(--sp-2);

  h3 { font-size: 16px; font-weight: 600; color: var(--text-main); }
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

.progress {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: 0 var(--sp-5) var(--sp-4);
}

.progress-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background-color: var(--border);
  transition: background-color var(--t-fast), transform var(--t-fast);

  &.done { background-color: var(--accent); opacity: 0.5; }
  &.active { background-color: var(--accent); transform: scale(1.35); }
}

.progress-label {
  margin-left: 8px;
  font-size: 11px;
  color: var(--text-muted);
}

.wizard-body {
  padding: var(--sp-2) var(--sp-5) var(--sp-4);
  overflow-y: auto;
  min-height: 220px;
}

.step-title {
  font-size: 15px;
  font-weight: 600;
  color: var(--text-main);
  margin-bottom: 8px;
}

.step-text {
  font-size: 13px;
  line-height: 1.6;
  color: var(--text-muted);
  margin-bottom: 12px;

  .token {
    padding: 1px 6px;
    border-radius: var(--radius-sm);
    background-color: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
  }

  kbd {
    padding: 2px 8px;
    border: 1px solid var(--border);
    border-bottom-width: 2px;
    border-radius: 4px;
    background-color: var(--bg-base);
    color: var(--text-main);
    font-size: 12px;
  }
}

.step-hint {
  font-size: 11px;
  color: var(--text-muted);
  opacity: 0.75;
  margin-top: 4px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-bottom: 12px;

  label {
    font-size: 12px;
    color: var(--text-muted);
    font-weight: 500;
  }

  input, textarea {
    padding: 8px 12px;
    border: 1px solid var(--input-border);
    border-radius: var(--radius-md);
    font-size: 13px;
    outline: none;
    background-color: var(--input-bg);
    color: var(--text-main);
    font-family: inherit;

    &:focus { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent-soft); }
    &.error { border-color: #d13438; }
  }

  textarea { resize: vertical; min-height: 80px; line-height: 1.5; }
}

.field-error {
  font-size: 11px;
  color: #d13438;
  margin: -8px 0 12px;
}

.wizard-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-3) var(--sp-5) var(--sp-4);
  border-top: 1px solid var(--border);
}

.footer-right { display: flex; gap: 8px; }

.btn-primary, .btn-secondary {
  padding: 8px 16px;
  border-radius: var(--radius-md);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  border: 1px solid transparent;
}

.btn-primary {
  background-color: var(--accent);
  color: var(--accent-contrast);

  &:hover { background-color: var(--accent-hover); }
}

.btn-secondary {
  background-color: transparent;
  color: var(--text-main);
  border-color: var(--input-border);

  &:hover { background-color: var(--hover-bg); }
}
</style>
