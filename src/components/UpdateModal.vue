<template>
  <div v-if="isOpen" class="modal-overlay" @click.self="closeModal">
    <div class="modal-content" role="dialog" aria-modal="true" :aria-label="t('update.title')">
      <div class="modal-header">
        <h3>{{ t('update.title') }}</h3>
        <span v-if="currentVersion" class="version-badge">v{{ currentVersion }}</span>
      </div>
      <p class="status-text" role="status">
        {{ t('update.' + status, { version: offer?.version }) }}
      </p>
      <div class="actions">
        <button v-if="enabled" :disabled="busy" class="primary-btn" @click="run">
          {{ t('update.' + (busy ? status : offer ? 'install' : 'check')) }}
        </button>
        <button :disabled="busy" @click="closeModal" class="secondary-btn">
          {{ t('common.close') }}
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'
import { useI18n } from 'vue-i18n'
import { flushAll, storage } from '../persistence'

const props = defineProps<{ isOpen: boolean }>()
const emit = defineEmits(['close'])
const { t } = useI18n()
type Offer = { id: string; version: string }
const currentVersion = ref(''),
  status = ref('initial'),
  enabled = ref(false),
  busy = ref(false)
const offer = ref<Offer | null>(null)
watch(
  () => props.isOpen,
  async (open) => {
    if (!open) return
    offer.value = null
    enabled.value = false
    status.value = 'initial'
    try {
      currentVersion.value = await getVersion()
      enabled.value = await invoke<boolean>('updates_enabled')
      if (!enabled.value) status.value = 'disabled'
    } catch {
      status.value = 'error'
    }
  },
  { immediate: true },
)
function closeModal() {
  if (!busy.value) emit('close')
}
async function run() {
  if (!enabled.value || busy.value || storage.locked) return
  busy.value = true
  try {
    if (!offer.value) {
      status.value = 'checking'
      offer.value = await invoke<Offer | null>('check_update')
      status.value = offer.value ? 'found' : 'latest'
      return
    }
    const id = offer.value.id
    offer.value = null
    storage.locked = true
    status.value = 'saving'
    try {
      await flushAll()
      status.value = 'downloading'
      await invoke('install_update', { id })
      status.value = 'success'
    } finally {
      storage.locked = false
    }
  } catch {
    status.value =
      status.value === 'saving'
        ? 'saveFailed'
        : status.value === 'downloading'
          ? 'installFailed'
          : 'error'
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.modal-overlay {
  position: fixed;
  top: 0;
  left: 0;
  width: 100vw;
  height: 100vh;
  background: rgba(0, 0, 0, 0.6);
  display: flex;
  justify-content: center;
  align-items: center;
  z-index: 1000;
}

/* Динамический фон и цвет текста на основе переменных темы */
.modal-content {
  background-color: var(--bg-color);
  color: var(--text-color);
  padding: 20px 30px;
  border-radius: 8px;
  min-width: 350px;
  box-shadow: 0 4px 15px rgba(0, 0, 0, 0.3);
}

/* Оформление шапки с версией */
.modal-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 15px;
}

h3 {
  margin: 0;
  color: var(--text-color); /* Жесткая привязка цвета текста заголовка */
  font-size: 1.2em;
}

.version-badge {
  background-color: #007bff;
  color: #ffffff;
  padding: 3px 10px;
  border-radius: 12px;
  font-size: 0.85em;
  font-weight: 600;
}

.status-text {
  margin-top: 10px;
  margin-bottom: 20px;
  font-size: 0.95em;
  color: var(--text-color);
  opacity: 0.8; /* Делаем текст статуса чуть менее контрастным */
}

/* Стили кнопок */
.actions {
  display: flex;
  gap: 10px;
  justify-content: flex-end;
}

.primary-btn,
.secondary-btn {
  padding: 8px 16px;
  border-radius: 6px;
  border: none;
  cursor: pointer;
  font-size: 14px;
  font-weight: 500;
  transition: all 0.2s ease;
}

.primary-btn {
  background-color: #007bff;
  color: #ffffff;
}

.primary-btn:hover:not(:disabled) {
  background-color: #0056b3;
}

.primary-btn:disabled {
  background-color: #888;
  color: #ccc;
  cursor: not-allowed;
}

/* Второстепенная кнопка использует полупрозрачность для адаптации под тему */
.secondary-btn {
  background-color: rgba(128, 128, 128, 0.2);
  color: var(--text-color);
}

.secondary-btn:hover {
  background-color: rgba(128, 128, 128, 0.4);
}
</style>
