<template>
  <div class="ask-root" :class="{ glass: glassOk }">
    <div class="ask-panel anim-pop-in">
      <div class="ask-header">
        <span class="ask-title">{{ t('ask.title') }}</span>
        <button class="ask-close" @click="cancel" :title="t('ask.cancelTitle')">✕</button>
      </div>

      <div class="ask-fields">
        <div v-for="label in labels" :key="label" class="ask-field anim-slide-up">
          <label>{{ label }}</label>
          <input
            :ref="el => setFieldRef(label, el as HTMLInputElement | null)"
            v-model="values[label]"
            type="text"
            spellcheck="false"
            @keydown.enter.prevent="nextOrSubmit(label)"
            @keydown.esc.prevent="cancel"
          />
        </div>
      </div>

      <div class="ask-actions">
        <button class="btn-secondary" @click="cancel">{{ t('common.cancel') }}</button>
        <button class="btn-primary" @click="submit">{{ t('ask.insert') }}</button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, reactive, onMounted, nextTick } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

const labels = ref<string[]>([])
const values = reactive<Record<string, string>>({})
const requestId = ref<number>(0)
const glassOk = ref(false)
const fieldRefs: Record<string, HTMLInputElement | null> = {}

function setFieldRef(label: string, el: HTMLInputElement | null) {
  fieldRefs[label] = el
}

async function focusFirst() {
  await nextTick()
  const first = labels.value[0]
  if (first) fieldRefs[first]?.focus()
}

function nextOrSubmit(current: string) {
  const idx = labels.value.indexOf(current)
  const next = labels.value[idx + 1]
  if (next) {
    fieldRefs[next]?.focus()
  } else {
    submit()
  }
}

async function submit() {
  await invoke('submit_ask', {
    requestId: requestId.value,
    values: { ...values },
  })
}

async function cancel() {
  await invoke('cancel_ask', { requestId: requestId.value })
}

// Читаем фактический статус стекла из класса на <html> (его ведёт main.ts)
function readGlassStatus() {
  glassOk.value = document.documentElement.classList.contains('native-glass')
}

onMounted(async () => {
  readGlassStatus()

  await listen<{ requestId: number; labels: string[] }>('ask-request', async (event) => {
    requestId.value = event.payload.requestId
    labels.value = event.payload.labels
    for (const l of labels.value) values[l] = ''
    readGlassStatus()
    await focusFirst()
  })

  // Потеря фокуса — отмена (как в picker)
  const win = getCurrentWindow()
  await win.onFocusChanged(({ payload }) => {
    if (!payload && labels.value.length > 0) cancel()
  })
})
</script>

<style scoped lang="scss">
.ask-root {
  height: 100vh;
  width: 100vw;
  display: flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  overflow: hidden;
}

.ask-panel {
  width: calc(100% - 24px);
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 18px;
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 12px;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.25);
}

.glass .ask-panel {
  background-color: color-mix(in srgb, var(--bg-panel) 65%, transparent);
}

.ask-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.ask-title { font-size: 14px; font-weight: 600; }

.ask-close {
  background: transparent;
  border: none;
  color: var(--text-muted);
  cursor: pointer;
  font-size: 13px;
  padding: 4px 8px;
  border-radius: var(--radius-sm);

  &:hover { background-color: var(--hover-bg); color: var(--text-main); }
}

.ask-fields { display: flex; flex-direction: column; gap: 12px; }

.ask-field {
  display: flex;
  flex-direction: column;
  gap: 4px;

  label {
    font-size: 12px;
    color: var(--text-muted);
    font-weight: 500;
  }

  input {
    padding: 8px 10px;
    border: 1px solid var(--input-border);
    border-radius: var(--radius-md);
    font-size: 13px;
    outline: none;
    background-color: var(--input-bg);
    color: var(--text-main);

    &:focus {
      border-color: var(--accent);
      box-shadow: 0 0 0 2px var(--accent-soft);
    }
  }
}

.ask-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

.btn-primary, .btn-secondary {
  padding: 7px 16px;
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
