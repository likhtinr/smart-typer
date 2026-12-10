<template>
  <div class="app-container">
    <section v-if="pendingClipboard" class="disk-alert" role="alert">
      <p>{{ t('clipRecovery.notice', { count: pendingClipboard }) }}</p>
      <p v-if="clipError">{{ clipError }}</p>
      <template v-if="clipChoice===null">
        <button @click="clipChoice=false">{{ t('clipRecovery.restore') }}</button>
        <button @click="clipChoice=true">{{ t('clipRecovery.remove') }}</button>
      </template>
      <template v-else>
        <p>{{ t(clipChoice ? 'clipRecovery.forget' : 'clipRecovery.replace') }}</p>
        <button :disabled="clipBusy" @click="resolveClip">{{ t(clipChoice ? 'clipRecovery.remove' : 'clipRecovery.restore') }}</button>
        <button :disabled="clipBusy" @click="clipChoice=null">{{ t('common.cancel') }}</button>
      </template>
    </section>
    <section v-if="!storage.ready" class="disk-alert" role="alert">
      <p>{{ storage.loading ? t('disk.loading') : t('disk.blocked') }}</p>
      <p>{{ storage.loadError }}</p>
      <button v-if="!storage.loading" @click="initialize">{{ t('disk.retry') }}</button>
      <button v-if="!storage.loading" @click="exitSafely()">{{ t('disk.exit') }}</button>
    </section>
    <template v-else>
    <section v-if="conflicts.length" class="disk-alert" role="status">
      {{ t('quality.total', { n: conflicts.length }) }}
      <button v-for="r in conflicts.filter(r=>r.activation!=='typo')" :key="r.id"
        @click="store.showTrash=false;store.activeId=r.id">{{ keyOf(r) }} · {{ r.description }}</button>
      <span v-if="conflicts.some(r=>r.activation==='typo')">{{ t('quality.typo') }}</span>
    </section>
    <section v-if="preview" class="phrase-preview" aria-live="polite">
      <strong>{{ t('picker.ready') }}</strong>
      <textarea ref="previewField" readonly rows="4" :value="preview.id ? preview.parts.join(t('quality.placeholder')) : preview.text" @focus="selectText" />
      <button :disabled="preview.busy" @click="copyPreview">{{ t('picker.copy') }}</button>
      <button :disabled="preview.busy" @click="preview=null">{{ t('common.close') }}</button>
      <span>{{ preview.error || (preview.id ? t('quality.onCopy') : t('picker.' + preview.status)) }}</span>
    </section>
    <section v-if="fallback" class="disk-alert" role="alert">
      <p>{{ fallback.reason }}</p>
      <template v-if="fallback.text">
        <p>Для ручной вставки выделите текст и скопируйте его. Копирование заменит содержимое буфера.</p>
        <textarea readonly rows="4" style="width:100%" :value="fallback.text" @focus="selectText" />
      </template>
      <button @click="fallback=null">{{ t('common.close') }}</button>
    </section>
    <section v-if="storage.notice" class="disk-alert" role="status">
      {{ storage.notice }} <button @click="storage.notice=''">{{ t('common.close') }}</button>
    </section>
    <section v-if="problem || storage.exitFailed" class="disk-alert" role="alert">
      {{ t('disk.failed') }} {{ problem }}
      <button :disabled="storage.locked" @click="retry">{{ t('disk.retry') }}</button>
      <template v-if="storage.exitFailed">
        <button @click="exitSafely()">{{ t('disk.exit') }}</button>
        <button @click="discard">{{ t('disk.discard') }}</button>
        <button @click="storage.exitFailed=false">{{ t('common.cancel') }}</button>
      </template>
    </section>
    <div class="workspace" :inert="storage.locked">
    <Toolbar class="toolbar" @open-onboarding="showOnboarding = true" />
    <div class="main-content">
      <Sidebar class="sidebar" />
      <Editor class="editor" />
    </div>
    <StatusBar class="status-bar" />
    <Toasts />
    <InputSettings />
    <OnboardingWizard
        :isOpen="showOnboarding"
        @close="showOnboarding = false; markOnboardingSeen()"
    />
    </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { ref, watch, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { conflicts, keyOf } from './ruleChecks'
import { storage,problem,loadStorage,retry,exitSafely } from './persistence'
import { listen, emit } from '@tauri-apps/api/event'
import { useI18n } from 'vue-i18n'
import { store } from './store'
import { applyStoredHotkey } from './hotkey'
import { notifyThemeChanged } from './glass'
import { toast } from './toast'
import { shouldShowOnboarding, markOnboardingSeen } from './onboarding'

import Toolbar from './components/Toolbar.vue'
import Sidebar from './components/Sidebar.vue'
import Editor from './components/Editor.vue'
import StatusBar from './components/StatusBar.vue'
import InputSettings from './components/InputSettings.vue'
import Toasts from './components/Toasts.vue'
import OnboardingWizard from './components/OnboardingWizard.vue'

const { t } = useI18n()

// Онбординг: первый запуск (флаг в localStorage) или повторный из меню
const showOnboarding = ref(false)

type Display = { parts: string[]; id: string | null }
const preview = ref<Display & { busy: boolean; error: string; text: string; status: 'untouched' | 'copied' | 'copyFailed' } | null>(null)
const previewField = ref<HTMLTextAreaElement>()
async function copyPreview() {
  const item = preview.value
  if (!item || item.busy) return
  item.busy = true
  item.error = ''
  if (item.id) {
    try {
      const numbers = await invoke<string[]>('claim_preview', { id: item.id })
      item.text = item.parts.map((part, i) => part + (numbers[i] ?? '')).join('')
      item.id = null
    } catch (e) {
      item.error = String(e)
      item.busy = false
      return
    }
  }
  try {
    await navigator.clipboard.writeText(item.text)
    item.status = 'copied'
  } catch {
    item.status = 'copyFailed'
    if (preview.value === item) {
      previewField.value?.focus()
      previewField.value?.select()
    }
  } finally { item.busy = false }
}

type Fallback = { reason: string, text: string }
const pendingClipboard=ref(0), clipBusy=ref(false), clipError=ref('')
const clipChoice=ref<boolean|null>(null)
async function resolveClip(){
  if(clipBusy.value || clipChoice.value===null)return
  clipBusy.value=true
  try{
    await invoke('resolve_clipboard',{discard:clipChoice.value})
    clipChoice.value=null
    clipError.value=''
    pendingClipboard.value=await invoke<number>('clipboard_pending')
    if(!pendingClipboard.value)fallback.value=null
  }catch(e){clipError.value=String(e)}
  finally{clipBusy.value=false}
}
const fallback = ref<Fallback | null>(null)
function selectText(event: FocusEvent) { (event.target as HTMLTextAreaElement).select() }
function discard(){if(window.confirm(t('disk.confirm')))void exitSafely(true)}
onMounted(async()=>{
  window.addEventListener('database-restored',()=>{preview.value=null;fallback.value=null})
  await listen<Display>('phrase-preview', e => {
    preview.value = { ...e.payload, text: e.payload.parts.join(''), busy: false, error: '', status: 'untouched' }
  })
  await listen<number>('clipboard-recovery',e=>{pendingClipboard.value=e.payload})
  await listen('insertion-complete',()=>{fallback.value=null})
  pendingClipboard.value=await invoke<number>('clipboard_pending').catch(()=>pendingClipboard.value)
  await listen<Fallback>('manual-insertion',e=>{fallback.value=e.payload})
  await listen('request-safe-exit',()=>{void exitSafely()})
  await listen<string>('storage-error',e=>{storage.systemError=e.payload})
  await listen<boolean>('pause-status',e=>{store.isPaused=e.payload})
  document.addEventListener('keydown',e=>{if(storage.locked)e.stopImmediatePropagation()},true)
  await initialize()
})
async function initialize(){
  await loadStorage()
  if(!storage.ready)return
  applyTheme();
  applyStoredHotkey();

  // Мастер первого запуска — после загрузки данных: шаг 1 может создать
  // правило, и список должен быть актуальным (база загружена).
  // Существующим пользователям (есть правила) автоматически не показываем:
  // флаг гасится, мастер остаётся доступен в «Настройки → Первые шаги…».
  if (shouldShowOnboarding()) {
    const hasUserRules = store.shortcuts.some(s => s.activation !== 'typo');
    if (hasUserRules) markOnboardingSeen();
    else showOnboarding.value = true;
  }

  pauseToastsReady=true
}

// Тост переключения паузы из любой точки (трей/меню/глобальный хоткей —
// все источники меняют store.isPaused через событие pause-status или команду)
let pauseToastsReady = false;
watch(() => store.isPaused, (paused) => {
  if (!pauseToastsReady) return;
  toast(paused ? t('app.pauseOn') : t('app.pauseOff'), paused ? 'info' : 'success');
});

// Логика темы оформления
const applyTheme = () => {
  localStorage.setItem('app-theme', store.theme);
  const isDark = store.theme === 'dark' ||
      (store.theme === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches);

  // Плавная смена темы: включаем переход только на момент переключения
  const root = document.documentElement;
  root.classList.add('theme-transition');
  root.setAttribute('data-theme', isDark ? 'dark' : 'light');
  setTimeout(() => root.classList.remove('theme-transition'), 250);

  // Синхронизируем тон нативного стекла (Mica/Vibrancy) и рамки окна с темой:
  // для 'system' уходит null — окно продолжает следовать теме ОС (review F1)
  notifyThemeChanged();

  // Уведомляем остальные окна (picker/ask) о смене темы
  emit('appearance-changed').catch(() => {});
}

watch(() => store.theme, applyTheme);

window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
  if (store.theme === 'system') applyTheme();
});
</script>

<style lang="scss">
* { box-sizing: border-box; margin: 0; padding: 0; }

body {
  height: 100vh;
  width: 100vw;
  overflow: hidden;
}

.app-container { display: flex; flex-direction: column; height: 100vh; }

.workspace { display:flex; flex:1; min-height:0; flex-direction:column; }
.phrase-preview { padding: 12px 16px; background: var(--bg-panel); color: var(--text-main); border-bottom: 1px solid var(--border); max-height: 40vh; overflow: auto; }
.phrase-preview textarea { display: block; width: 100%; margin: 8px 0; }
.phrase-preview button { padding: 5px 9px; margin-right: 8px; cursor: pointer; }
.disk-alert { padding:12px 16px; background:#fff1cf; color:#392d10; overflow-wrap:anywhere; max-height:40vh; overflow:auto; }
.disk-alert button { margin:4px 6px; padding:5px 9px; color:#252525; background:#fff; border:1px solid #a48d65; border-radius:5px; cursor:pointer; }
.toolbar {
  flex-shrink: 0;
  background-color: var(--bg-panel);
  border-bottom: 1px solid var(--border);
}

.main-content { display: flex; flex: 1; min-height: 0; }

.sidebar {
  width: 280px;
  flex-shrink: 0;
  background-color: var(--bg-sidebar);
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
}

.editor {
  flex: 1;
  background-color: var(--bg-panel);
  padding: var(--sp-5) var(--sp-6);
  overflow-y: auto;
}

.status-bar {
  flex-shrink: 0;
  height: 28px;
  background-color: var(--bg-base);
  border-top: 1px solid var(--border);
  display: flex;
  align-items: center;
  padding: 0 var(--sp-4);
  font-size: 11px;
  color: var(--text-muted);
}

/* Нативное стекло (Mica/Vibrancy): панели становятся полупрозрачными,
   чтобы эффект проступал сквозь интерфейс */
.native-glass {
  .toolbar,
  .editor { background-color: color-mix(in srgb, var(--bg-panel) 72%, transparent); }

  .sidebar { background-color: color-mix(in srgb, var(--bg-sidebar) 68%, transparent); }

  .status-bar { background-color: color-mix(in srgb, var(--bg-base) 68%, transparent); }
}
</style>
