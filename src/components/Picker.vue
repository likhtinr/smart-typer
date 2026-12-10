<template>
  <div class="picker-root" :class="{ glass: glassOk }">
    <div class="picker-panel anim-pop-in">
      <div class="picker-search">
        <svg class="search-icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="11" cy="11" r="7"></circle>
          <line x1="21" y1="21" x2="16.5" y2="16.5"></line>
        </svg>
        <input
          ref="searchInput"
          v-model="query"
          type="text"
          :placeholder="t('picker.searchPlaceholder')"
          spellcheck="false"
          @keydown.down.prevent="move(1)"
          @keydown.up.prevent="move(-1)"
          @keydown.enter.prevent="selectCurrent"
          @keydown.esc.prevent="close"
        />
        <kbd class="esc-hint">Esc</kbd>
        <button class="close-btn" @click="close" :title="t('common.closeEsc')">
          <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
            <line x1="18" y1="6" x2="6" y2="18"></line>
            <line x1="6" y1="6" x2="18" y2="18"></line>
          </svg>
        </button>
      </div>

      <p v-if="copyOnly" class="copy-hint">
        {{ t('picker.menuHint') }}
        {{ shortcut ? t('picker.direct', { shortcut }) : t('picker.configure') }}
      </p>
      <div class="picker-list" ref="listEl">
        <div
          v-for="(rule, idx) in filtered"
          :key="rule.id"
          class="picker-item"
          :class="{ active: idx === activeIndex }"
          @click="select(rule)"
          @mouseenter="activeIndex = idx"
        >
          <div class="item-main">
            <span class="item-trigger mono">{{ rule.activation !== 'none' ? rule.activation : '' }}{{ rule.trigger }}</span>
            <span class="item-desc">{{ rule.description || '—' }}</span>
          </div>
          <div class="item-badges">
            <span v-if="rule.folderName" class="badge badge-folder" :title="t('picker.folderBadgeTitle', { name: rule.folderName })">{{ rule.folderName }}</span>
            <span v-if="rule.hasAsk" class="badge badge-form" :title="t('picker.formBadgeTitle')">{{ t('picker.formBadge') }}</span>
            <span v-if="rule.variants > 1" class="badge" :title="t('picker.variantsTitle')">×{{ rule.variants }}</span>
          </div>
        </div>

        <div v-if="filtered.length === 0" class="picker-empty">
          {{ rules.length === 0 ? t('picker.emptyNoRules') : t('common.notFound') }}
        </div>
      </div>

      <div class="picker-footer">
        <span><kbd>↑</kbd><kbd>↓</kbd> {{ t('picker.nav') }}</span>
        <span><kbd>Enter</kbd> {{ t(copyOnly ? 'picker.preview' : 'picker.insert') }}</span>
        <span class="rules-count">{{ t('picker.count', { shown: filtered.length, total: rules.length }) }}</span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted, nextTick, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

interface PickerRule {
  id: string
  trigger: string
  activation: string
  description: string
  hasAsk: boolean
  variants: number
  /** Имя папки для бейджа (PLAN.md 4.1); null — без папки */
  folderName: string | null
}

const copyOnly = ref(false)
const shortcut = ref('')
async function refreshMode() {
  copyOnly.value = await invoke<boolean>('picker_copy_only')
  shortcut.value = copyOnly.value ? (await invoke<[string, string]>('registered_shortcuts'))[0] : ''
}

const rules = ref<PickerRule[]>([])
const query = ref('')
const activeIndex = ref(0)
const searchInput = ref<HTMLInputElement | null>(null)
const listEl = ref<HTMLElement | null>(null)
const glassOk = ref(false)

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return rules.value
  // Сначала точное начало триггера, потом описание
  const byTrigger = rules.value.filter(r => r.trigger.toLowerCase().startsWith(q))
  const byOther = rules.value.filter(
    r => !byTrigger.includes(r) &&
      (r.trigger.toLowerCase().includes(q) || (r.description || '').toLowerCase().includes(q))
  )
  return [...byTrigger, ...byOther]
})

watch(query, () => { activeIndex.value = 0 })
watch(activeIndex, async (idx) => {
  await nextTick()
  const el = listEl.value?.children[idx] as HTMLElement | undefined
  el?.scrollIntoView({ block: 'nearest' })
})

async function loadRules() {
  rules.value = await invoke<PickerRule[]>('get_picker_rules')
}

// Читаем фактический статус стекла из класса на <html> (его ведёт main.ts)
function readGlassStatus() {
  glassOk.value = document.documentElement.classList.contains('native-glass')
}

async function focusSearch() {
  query.value = ''
  activeIndex.value = 0
  await nextTick()
  searchInput.value?.focus()
}

function move(delta: number) {
  if (filtered.value.length === 0) return
  activeIndex.value = (activeIndex.value + delta + filtered.value.length) % filtered.value.length
}

async function select(rule: PickerRule) {
  // Окно скрывает Rust-сторона, она же вернёт фокус исходному приложению
  await invoke('picker_select', { ruleId: rule.id })
}

async function selectCurrent() {
  const rule = filtered.value[activeIndex.value]
  if (rule) await select(rule)
}

async function close() {
  await invoke('picker_close')
}

onMounted(async () => {
  // Класс native-glass на <html> ведёт main.ts (watchGlassStatus) —
  // здесь только читаем его при показе панели (review F3: без дубля listener'ов)
  readGlassStatus()
  await listen('picker-show', async () => {
    await Promise.all([loadRules(), refreshMode()])
    await focusSearch()
    readGlassStatus()
  })

  await Promise.all([loadRules(), refreshMode()])
  await focusSearch()

  // Esc и потеря фокуса — закрываем панель
  const win = getCurrentWindow()
  await win.onFocusChanged(({ payload }) => {
    if (!payload) close()
  })
})
</script>

<style scoped lang="scss">
.picker-root {
  height: 100vh;
  width: 100vw;
  display: flex;
  align-items: flex-start;
  justify-content: center;
  background: transparent;
  overflow: hidden;
}

.picker-panel {
  margin-top: var(--sp-7);
  width: calc(100% - var(--sp-6));
  max-height: calc(100vh - 2 * var(--sp-7));
  display: flex;
  flex-direction: column;
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 12px;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.25);
  overflow: hidden;
}

/* Если нативное стекло сработало — панель полупрозрачная */
.glass .picker-panel {
  background-color: color-mix(in srgb, var(--bg-panel) 65%, transparent);
  backdrop-filter: blur(2px);
}

.copy-hint { margin: 0; padding: 10px 14px; font-size: 13px; line-height: 1.45; color: var(--text-main); border-bottom: 1px solid var(--border); }

.picker-search {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 14px;
  border-bottom: 1px solid var(--border);
  background-color: var(--bg-base);

  .search-icon { color: var(--text-muted); flex-shrink: 0; }

  input {
    flex: 1;
    border: none;
    outline: none;
    background: transparent;
    font-size: 14px;
    color: var(--text-main);

    &::placeholder { color: var(--text-muted); }
  }
}

.esc-hint {
  font-size: 10px;
  color: var(--text-muted);
}

.close-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  padding: 0;
  flex-shrink: 0;
  background: transparent;
  border: none;
  color: var(--text-muted);
  border-radius: var(--radius-sm);
  cursor: pointer;

  &:hover {
    background-color: rgba(209, 52, 56, 0.1);
    color: #d13438;
  }
}

kbd {
  display: inline-block;
  padding: 1px 6px;
  font-size: 10px;
  border: 1px solid var(--border);
  border-bottom-width: 2px;
  border-radius: 4px;
  background-color: var(--bg-base);
  color: var(--text-muted);
  margin: 0 2px;
}

.picker-list {
  flex: 1;
  overflow-y: auto;
  padding: 6px;
}

.picker-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 8px 10px;
  border-radius: 6px;
  cursor: pointer;
  transition: background-color var(--t-fast);

  &.active {
    background-color: var(--accent);
    color: var(--accent-contrast);

    .item-desc { color: color-mix(in srgb, var(--accent-contrast) 80%, transparent); }
    .badge { border-color: color-mix(in srgb, var(--accent-contrast) 40%, transparent); color: var(--accent-contrast); }
  }
}

.item-main {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.item-trigger { font-size: 13px; font-weight: 600; }
.item-desc {
  font-size: 12px;
  color: var(--text-muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.item-badges { display: flex; gap: 4px; flex-shrink: 0; }
.badge {
  font-size: 10px;
  padding: 1px 6px;
  border-radius: 10px;
  border: 1px solid var(--border);
  color: var(--text-muted);
  max-width: 120px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.badge-form { border-color: var(--accent); color: var(--accent); }
.badge-folder { border-style: dashed; }

.picker-empty {
  padding: 32px 16px;
  text-align: center;
  font-size: 13px;
  color: var(--text-muted);
}

.picker-footer {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 8px 14px;
  border-top: 1px solid var(--border);
  background-color: var(--bg-base);
  font-size: 11px;
  color: var(--text-muted);

  .rules-count { margin-left: auto; }
}
</style>
