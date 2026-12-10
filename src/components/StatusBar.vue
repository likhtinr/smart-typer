<template>
  <div class="status-bar">
    <button class="status-indicator" :class="{paused:store.isPaused||input.policy.manualOnly||input.listener!=='running'||issues.length}" :title="t('guard.title')" @click="settingsOpen.value=true">
      <span class="dot"></span>
      {{ issues.length ? t('guard.warning') : store.isPaused ? t('statusbar.paused') : input.policy.manualOnly ? t('guard.only') : input.listener==='running' ? t('statusbar.active') : t('guard.waiting') }}
    </button>
    <span role="status">{{ problem ? t('disk.failed') : storage.rulesPending || storage.varsPending ? t('disk.saving') : t('disk.saved') }}</span>
    <div class="status-right">
      <span v-if="glassOk" class="status-chip" :title="t('statusbar.glassTitle')">{{ t('statusbar.glassChip') }}</span>
      <span v-if="pauseHotkey" class="status-chip" :title="t('statusbar.pauseChipTitle')">⏸ {{ pauseHotkey }}</span>
      <span v-if="pickerHotkey" class="status-chip" :title="pickerHotkey">⚡ {{ pickerHotkey }}</span>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import { useI18n } from 'vue-i18n'
import {input,issues,settingsOpen,refreshInput} from '../guard'
import { storage,problem } from '../persistence'
import { store } from '../store'
import { pickerHotkey, pauseHotkey } from '../hotkey'

const { t } = useI18n()

const unlisteners: Array<() => void> = []
const glassOk = ref(false)

let timer: ReturnType<typeof setInterval>
onMounted(async () => {
  void refreshInput()
  timer=setInterval(refreshInput,1000)
  unlisteners.push(await listen<boolean>('pause-status', (event) => {
    store.isPaused = event.payload;
  }))
  // Статус стекла меняется динамически (настройка вкл/выкл) — следим за событием
  unlisteners.push(await listen<boolean>('glass-status', (event) => {
    glassOk.value = event.payload
  }))
  glassOk.value = await invoke<boolean>('get_glass_status').catch(() => false)
})

onUnmounted(() => {
  clearInterval(timer)
  unlisteners.forEach(un => un())
})
</script>

<style scoped>
.status-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  padding: 0 4px;
  font-size: 11px;
}
.status-right { display: flex; gap: 8px; }
.status-chip {
  padding: 2px 8px;
  border-radius: 10px;
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  color: var(--text-muted);
  font-size: 10px;
}
.status-indicator {
  cursor:pointer; border:0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 3px 10px;
  border-radius: 12px;
  color: var(--accent-contrast);
  background: var(--accent);
  transition: background-color var(--t-normal);
}
.status-indicator.paused { background: #e07b00; }
.status-indicator .dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
  animation: pulse-dot 2s ease-in-out infinite;
}
.status-indicator.paused .dot { animation: none; }
</style>
