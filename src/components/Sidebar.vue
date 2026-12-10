<template>
  <div class="sidebar-container">

    <div class="search-box">
      <input
          ref="searchBox"
          type="text"
          v-model="searchQuery"
          :placeholder="t('sidebar.searchPlaceholder')"
      />
    </div>
    <!-- НОВЫЕ ВКЛАДКИ -->
    <div class="tabs">
      <button :class="{ active: !store.showTrash }" @click="store.showTrash = false; store.activeId = null">{{ t('sidebar.tabActive') }}</button>
      <button :class="{ active: store.showTrash }" @click="store.showTrash = true; store.activeId = null">{{ t('sidebar.tabTrash') }}</button>
    </div>

    <div class="list-header">
      <span class="col-shortcut">{{ t('sidebar.colTrigger') }}</span>
      <span class="col-desc">{{ t('sidebar.colDesc') }}</span>
      <!-- Кнопка видна всегда на вкладке «Активные» (review F1): иначе
           первую папку создать невозможно — группировка появляется только
           когда папки уже есть -->
      <button
          v-if="!store.showTrash"
          class="add-folder-btn"
          :title="t('sidebar.newFolderTitle')"
          @click="startCreateFolder"
      >{{ t('sidebar.addFolder') }}</button>
    </div>

    <!-- Создание папки (inline) -->
    <div v-if="creatingFolder" class="folder-create-row">
      <input
          ref="createInput"
          v-model="newFolderName"
          type="text"
          maxlength="200"
          :placeholder="t('sidebar.folderNamePlaceholder')"
          :class="{ error: createError }"
          @keyup.enter="confirmCreateFolder"
          @keyup.esc="creatingFolder = false"
          @blur="confirmCreateFolder"
      />
    </div>

    <div class="shortcuts-list">

      <!-- РЕЖИМ ПОИСКА / КОРЗИНА: плоский список (как раньше) + бейдж папки -->
      <template v-if="!groupedMode">
        <TransitionGroup name="list-fade">
          <div
              class="list-item"
              v-for="item in flatItems"
              :key="item.id"
              :data-id="item.id"
              :class="{ active: item.id === store.activeId }"
              @click="store.activeId = item.id"
              @mouseenter="showPreview(item, $event)"
              @mouseleave="hidePreview"
          >
            <span class="col-shortcut" :title="item.trigger">
              {{ item.activation !== 'none' ? item.activation : '' }}{{ item.trigger }}
            </span>
            <span class="col-desc">
              {{ item.description }}
              <span v-if="!store.showTrash && store.folderName(item.folderId)" class="folder-badge" :title="t('sidebar.folderBadgeTitle', { name: store.folderName(item.folderId) })">
                {{ store.folderName(item.folderId) }}
              </span>
              <span v-if="item.contents.length > 1" class="variant-badge" :title="t('sidebar.variantsTitle', { n: item.contents.length })">
                ×{{ item.contents.length }}
              </span>
            </span>
          </div>
        </TransitionGroup>

        <div v-if="flatItems.length === 0" class="empty-list anim-fade-in">
          <div>{{ emptyText }}</div>
          <button
              v-if="!searchQuery && !store.showTrash"
              class="sample-btn"
              @click="loadSample"
          >{{ t('sidebar.loadSample') }}</button>
        </div>
      </template>

      <!-- ГРУППИРОВКА ПО ПАПКАМ: только вкладка «Активные» без поиска -->
      <template v-else>
        <div
            v-for="group in groups"
            :key="group.id ?? '__none__'"
            class="folder-group"
            :class="{ 'drop-target': dragOverFolder === group.id && draggingRuleId !== null }"
            @dragenter.prevent
            @dragover.prevent="dragOverFolder = group.id"
            @dragleave="onGroupDragLeave(group.id, $event)"
            @drop.prevent="onDrop(group.id)"
        >
          <!-- Заголовок папки (у «Без папки» — без действий) -->
          <div v-if="group.id !== null" class="folder-header" @click="store.toggleCollapsed(group.id!)">
            <span class="folder-arrow">{{ store.isCollapsed(group.id!) ? '▸' : '▾' }}</span>
            <template v-if="renamingFolderId === group.id">
              <input
                  ref="renameInput"
                  v-model="renameValue"
                  class="folder-rename-input"
                  maxlength="200"
                  @click.stop
                  @keyup.enter="confirmRename"
                  @keyup.esc="renamingFolderId = null"
                  @blur="confirmRename"
              />
            </template>
            <template v-else>
              <span class="folder-name" :title="group.name">{{ group.name }}</span>
              <span class="folder-count">{{ group.rules.length }}</span>
              <span class="folder-actions" @click.stop>
                <button class="folder-action-btn" :title="t('sidebar.renameTitle')" @click="startRename(group.id!, group.name)">✎</button>
                <button class="folder-action-btn danger" :title="t('sidebar.deleteFolderTitle')" @click="removeFolder(group.id!, group.name)">✕</button>
              </span>
            </template>
          </div>
          <div v-else class="folder-header none-folder" @click="store.toggleCollapsed(NONE_KEY)">
            <span class="folder-arrow">{{ store.isCollapsed(NONE_KEY) ? '▸' : '▾' }}</span>
            <span class="folder-name">{{ t('sidebar.noFolder') }}</span>
            <span class="folder-count">{{ group.rules.length }}</span>
          </div>

          <div v-if="!store.isCollapsed(group.id ?? NONE_KEY)" class="folder-items">
            <TransitionGroup name="list-fade">
              <div
                  class="list-item"
                  v-for="item in group.rules"
                  :key="item.id"
                  :data-id="item.id"
                  :class="{ active: item.id === store.activeId }"
                  :draggable="true"
                  @dragstart="onDragStart(item.id, $event)"
                  @dragend="onDragEnd"
                  @click="store.activeId = item.id"
                  @mouseenter="showPreview(item, $event)"
                  @mouseleave="hidePreview"
              >
                <span class="col-shortcut" :title="item.trigger">
                  {{ item.activation !== 'none' ? item.activation : '' }}{{ item.trigger }}
                </span>
                <span class="col-desc">
                  {{ item.description }}
                  <span v-if="item.contents.length > 1" class="variant-badge" :title="t('sidebar.variantsTitle', { n: item.contents.length })">
                    ×{{ item.contents.length }}
                  </span>
                </span>
              </div>
            </TransitionGroup>
          </div>
        </div>
      </template>
    </div>

    <!-- Карточка правила: мини-превью текста при наведении (IDEAS.md §3).
         Teleport на body: popup не обрезается overflow сайдбара. -->
    <Teleport to="body">
      <div
          v-if="preview"
          class="rule-preview anim-fade-in"
          :style="{ top: previewPos.top + 'px', left: previewPos.left + 'px' }"
      >
        <div class="preview-trigger mono">{{ preview.activation !== 'none' ? preview.activation : '' }}{{ preview.trigger }}</div>
        <div v-if="preview.description && preview.description !== preview.trigger" class="preview-desc">{{ preview.description }}</div>
        <div class="preview-body">{{ previewText }}</div>
        <div v-if="preview.contents.length > 1" class="preview-more">
          {{ t('sidebar.variantsTitle', { n: preview.contents.length }) }}
        </div>
      </div>
    </Teleport>

  </div>
</template>

<script setup lang="ts">
import { ref, computed, nextTick, watch, onMounted, onUnmounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { store, type ShortcutRule } from '../store'
import { toast } from '../toast'
import { sampleRules } from '../samples'
import { sendRuleToTrash } from '../ruleActions'

const { t } = useI18n()

const searchQuery = ref('')
const searchBox = ref<HTMLInputElement | null>(null)

// Ключ свёрнутости для группы «Без папки» (её id = null, а localStorage-ключ строковый)
const NONE_KEY = '__none__'

/** Группировка активна только на вкладке «Активные» при пустом поиске
 * и когда есть хотя бы одна папка (PLAN.md 4.1: без папок — прежний плоский вид). */
const groupedMode = computed(() =>
    !store.showTrash && !searchQuery.value.trim() && store.folders.length > 0
)

/** Правила текущей вкладки (без опечаток), отфильтрованные поиском.
 * Поиск — по триггеру, описанию И содержимому фраз (IDEAS.md quick win №7:
 * пользователь чаще помнит текст фразы, а не триггер). */
const visibleItems = computed(() => {
  const query = (searchQuery.value || '').trim().toLowerCase()
  return (store.shortcuts || []).filter(item => {
    // Правила опечаток живут в отдельном словаре (Правка → Словарь опечаток)
    if (item.activation === 'typo') return false;

    // Показывать активные или корзину?
    const isTrashMatch = store.showTrash ? item.isDeleted : !item.isDeleted;
    if (!isTrashMatch) return false;

    // Пустой запрос — не считаем совпадения (иначе join/toLowerCase по всем
    // contents пересчитывался бы на каждое нажатие клавиши в редакторе —
    // computed зависит от store.shortcuts, review F4)
    if (!query) return true;

    const desc = (item.description || '').toLowerCase()
    const trig = (item.trigger || '').toLowerCase()
    const body = (item.contents || []).join('\n').toLowerCase()
    return desc.includes(query) || trig.includes(query) || body.includes(query)
  })
})

// Плоский список (поиск/корзина/нет папок)
const flatItems = visibleItems

// Группы: папки по порядку + «Без папки» внизу.
// В «Без папки» попадают и правила с «висячей» ссылкой на отсутствующую
// папку (например, повреждённый folders.json) — иначе они пропали бы из списка.
const groups = computed(() => {
  const items = visibleItems.value
  const folderIds = new Set(store.folders.map(f => f.id))
  return [
    ...store.folders.map(f => ({
      id: f.id as string | null,
      name: f.name,
      rules: items.filter(r => r.folderId === f.id)
    })),
    {
      id: null as string | null,
      name: t('sidebar.noFolder'),
      rules: items.filter(r => !r.folderId || !folderIds.has(r.folderId))
    }
  ]
})

// --- ПУСТОЕ СОСТОЯНИЕ С ПРИМЕРОМ (IDEAS.md §3) ---
const emptyText = computed(() =>
  searchQuery.value
    ? t('common.notFound')
    : store.showTrash
      ? t('sidebar.emptyTrash')
      : t('sidebar.emptyActive')
)

/** «Загрузить пример»: локализованные демо-правила (samples.ts). */
function loadSample() {
  const samples = sampleRules()
  store.shortcuts = [...store.shortcuts, ...samples]
  store.activeId = samples[0].id
}

// --- КАРТОЧКА ПРАВИЛА: мини-превью при наведении (IDEAS.md §3) ---
const preview = ref<ShortcutRule | null>(null)
const previewPos = ref({ top: 0, left: 0 })
let previewTimer: ReturnType<typeof setTimeout> | null = null

/** Первый непустой вариант текста, обрезанный до разумного размера. */
const previewText = computed(() => {
  if (!preview.value) return ''
  const body = preview.value.contents.find(c => c.trim()) ?? ''
  const oneLine = body.replace(/\s*\n\s*/g, ' ⏎ ').trim()
  return oneLine.length > 220 ? oneLine.slice(0, 220) + '…' : oneLine
})

// Задержка показа: превью не должно мелькать при быстром движении мыши
const PREVIEW_DELAY = 350

function showPreview(item: ShortcutRule, e: MouseEvent) {
  if (previewTimer) clearTimeout(previewTimer)
  const row = e.currentTarget as HTMLElement
  previewTimer = setTimeout(() => {
    const rect = row.getBoundingClientRect()
    preview.value = item
    // Справа от сайдбара, по верху строки; ниже не уезжаем за окно
    const left = Math.min(rect.right + 8, window.innerWidth - 340)
    const top = Math.min(rect.top, window.innerHeight - 180)
    previewPos.value = { top: Math.max(8, top), left: Math.max(8, left) }
  }, PREVIEW_DELAY)
}

function hidePreview() {
  if (previewTimer) clearTimeout(previewTimer)
  preview.value = null
}

// --- КЛАВИАТУРНАЯ НАВИГАЦИЯ (IDEAS.md §3 «Повседневный UX») ---
// ↑/↓ — выбор правила в списке (в том числе из строки поиска), Enter —
// открыть первое найденное, Ctrl+N — новое правило, Ctrl+F — фокус в поиск,
// Delete — активное правило в корзину (с тостом «Отменить»),
// Esc в поиске — очистить/покинуть поле.

/** Плоский порядок видимых правил: в режиме групп — по группам сверху вниз,
 * свёрнутые пропускаем; иначе — порядок плоского списка. */
const orderedVisible = computed<ShortcutRule[]>(() => {
  if (!groupedMode.value) return flatItems.value
  const out: ShortcutRule[] = []
  for (const g of groups.value) {
    if (!store.isCollapsed(g.id ?? NONE_KEY)) out.push(...g.rules)
  }
  return out
})

/** Прокрутить строку правила в зону видимости (по data-id). */
async function scrollRuleIntoView(id: string) {
  await nextTick()
  document.querySelector(`.list-item[data-id="${CSS.escape(id)}"]`)
    ?.scrollIntoView({ block: 'nearest' })
}

/** Сдвинуть выбор на delta позиций в видимом списке. */
function moveSelection(delta: number) {
  const items = orderedVisible.value
  if (items.length === 0) return
  const idx = items.findIndex(s => s.id === store.activeId)
  let next: number
  if (idx === -1) {
    // Ничего не выбрано: вниз — первое, вверх — последнее
    next = delta > 0 ? 0 : items.length - 1
  } else {
    next = Math.min(items.length - 1, Math.max(0, idx + delta))
  }
  const rule = items[next]
  if (rule && rule.id !== store.activeId) {
    store.activeId = rule.id
    scrollRuleIntoView(rule.id)
  }
}

/** Фокус в поле ввода/текста? (Delete там не перехватываем — удаляет текст) */
function isTypingTarget(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false
  const tag = el.tagName
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable
}

/** Цель — readonly-поле записи хоткея в Toolbar? Единственные readonly-INPUT
 * в приложении — поля записи сочетаний (Toolbar): пока туда «печатается»
 * хоткей, Ctrl+N/Ctrl+F не должны уводить фокус или создавать правило
 * (review F2). Точечный guard: обычные поля редактора/поиск не блокируются
 * (review #2, regression 2). */
function isHotkeyRecordingTarget(el: EventTarget | null): boolean {
  return el instanceof HTMLInputElement && el.readOnly
}

/** Открыта ли модалка главного окна? Все оверлеи (TypoDict/Variables/Stats/
 * Update/Onboarding) используют .modal-overlay — пока он в DOM, глобальные
 * шорткаты не должны выполнять действия «вслепую» под оверлеем (review F1). */
function isModalOpen(): boolean {
  return document.querySelector('.modal-overlay') !== null
}

function onDocumentKeydown(e: KeyboardEvent) {
  const inSearch = e.target === searchBox.value

  // Ctrl+N — новое правило (из любого места главного окна, кроме полей
  // записи хоткеев и открытых модалок)
  if (e.ctrlKey && !e.shiftKey && !e.altKey && e.code === 'KeyN') {
    // Автоповтор не должен создавать десятки правил при удержании (review F3);
    // guard точечный — стрелкам автоповтор оставлен (review #2, regression 1)
    if (e.repeat || isModalOpen() || isHotkeyRecordingTarget(e.target)) return
    e.preventDefault()
    store.addShortcut()
    return
  }
  // Ctrl+F — фокус в поиск сайдбара (вместо браузерного, которого нет в Tauri)
  if (e.ctrlKey && !e.shiftKey && !e.altKey && e.code === 'KeyF') {
    if (isModalOpen() || isHotkeyRecordingTarget(e.target)) return
    e.preventDefault()
    searchBox.value?.focus()
    searchBox.value?.select()
    return
  }

  // Стрелки: из строки поиска — всегда; из других полей ввода — не мешаем;
  // при открытой модалке — не перехватываем вовсе (список под оверлеем).
  // Автоповтор (удержание) намеренно работает — листание длинного списка.
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    if (isModalOpen()) return
    if (inSearch || !isTypingTarget(e.target)) {
      e.preventDefault()
      moveSelection(e.key === 'ArrowDown' ? 1 : -1)
    }
    return
  }

  // Enter в поиске — открыть первое найденное (или текущее, если в списке)
  if (e.key === 'Enter' && inSearch) {
    const items = orderedVisible.value
    if (items.length === 0) return
    e.preventDefault()
    const current = items.find(s => s.id === store.activeId)
    const rule = current ?? items[0]
    store.activeId = rule.id
    scrollRuleIntoView(rule.id)
    return
  }

  // Delete — активное правило в корзину (обратимо, тост «Отменить»).
  // В полях ввода (включая поиск) не перехватываем — там Delete удаляет текст.
  // Автоповтор безопасен сам по себе (rule.isDeleted → guard в sendRuleToTrash),
  // но repeat отсекаем, чтобы не спамить одинаковыми тостами.
  if (e.key === 'Delete' && !isTypingTarget(e.target)) {
    if (e.repeat || isModalOpen()) return
    const rule = store.activeShortcut
    if (rule && !rule.isDeleted) {
      e.preventDefault()
      sendRuleToTrash(rule)
    }
    return
  }

  // Esc в поиске: сначала гасим запрос, потом уходим из поля
  if (e.key === 'Escape' && inSearch) {
    if (searchQuery.value) {
      searchQuery.value = ''
    } else {
      searchBox.value?.blur()
    }
  }
}

onMounted(() => document.addEventListener('keydown', onDocumentKeydown))
onUnmounted(() => document.removeEventListener('keydown', onDocumentKeydown))

// --- СОЗДАНИЕ ПАПКИ ---
const creatingFolder = ref(false)
const newFolderName = ref('')
const createError = ref(false)
const createInput = ref<HTMLInputElement | null>(null)

async function startCreateFolder() {
  creatingFolder.value = true
  newFolderName.value = ''
  createError.value = false
  await nextTick()
  createInput.value?.focus()
}

function confirmCreateFolder() {
  if (!creatingFolder.value) return
  const name = newFolderName.value.trim()
  if (!name) {
    creatingFolder.value = false
    return
  }
  if (store.addFolder(name) === null) {
    // Пустое имя или дубликат — оставляем поле открытым для исправления
    createError.value = true
    return
  }
  creatingFolder.value = false
}

// --- ПЕРЕИМЕНОВАНИЕ ПАПКИ ---
const renamingFolderId = ref<string | null>(null)
const renameValue = ref('')
const renameInput = ref<HTMLInputElement[] | HTMLInputElement | null>(null)

async function startRename(id: string, name: string) {
  renamingFolderId.value = id
  renameValue.value = name
  await nextTick()
  const el = Array.isArray(renameInput.value) ? renameInput.value[0] : renameInput.value
  el?.focus()
  el?.select()
}

function confirmRename() {
  if (renamingFolderId.value === null) return
  const id = renamingFolderId.value
  const name = renameValue.value.trim()
  renamingFolderId.value = null
  if (!name) return
  if (!store.renameFolder(id, name)) {
    // Дубликат имени — откат не нужен: папка осталась с прежним именем
  }
}

// Удаление папки — обратимое действие: вместо confirm() удаляем сразу
// и предлагаем «Отменить» тостом (IDEAS.md §3). Откат восстанавливает
// папку (с прежним id — привязки folderId правил при удалении обнуляются,
// поэтому запоминаем их заранее).
function removeFolder(id: string, name: string) {
  const affected = store.shortcuts
    .filter((s: ShortcutRule) => s.folderId === id)
    .map((s: ShortcutRule) => ({ rule: s, folderId: s.folderId }))
  const index = store.folders.findIndex((f: { id: string }) => f.id === id)
  if (index === -1) return
  const folder = { ...store.folders[index] }

  store.removeFolder(id)

  toast(t('toasts.folderDeleted', { name }), 'info', undefined, {
    actionLabel: t('common.undo'),
    onAction: () => {
      // Возвращаем папку на прежнюю позицию (или в конец, если список изменился)
      const insertAt = Math.min(index, store.folders.length)
      store.folders.splice(insertAt, 0, folder)
      // Восстанавливаем привязки затронутых правил
      for (const a of affected) a.rule.folderId = a.folderId
    },
  })
}

// --- DRAG-AND-DROP ПЕРЕНОСА ПРАВИЛ ---
// Работает только когда в tauri.conf.json у окна main "dragDropEnabled": false —
// иначе нативный перехватчик drag-n-drop Tauri (WebView2) не даёт HTML5-событиям
// дойти до страницы.
const draggingRuleId = ref<string | null>(null)
const dragOverFolder = ref<string | null | undefined>(undefined)

function onDragStart(ruleId: string, e: DragEvent) {
  draggingRuleId.value = ruleId
  if (e.dataTransfer) {
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('text/plain', ruleId)
  }
}

function onDragEnd() {
  draggingRuleId.value = null
  dragOverFolder.value = undefined
}

/** dragleave срабатывает и при переходе на дочерний элемент группы —
 * гасим подсветку, только если курсор реально покинул группу. */
function onGroupDragLeave(groupId: string | null, e: DragEvent) {
  if (dragOverFolder.value !== groupId) return
  const related = e.relatedTarget as Node | null
  if (related && (e.currentTarget as HTMLElement).contains(related)) return
  dragOverFolder.value = undefined
}

function onDrop(folderId: string | null) {
  // Приоритет — собственный drag (draggingRuleId); dataTransfer — резервный
  // канал (например, если dragstart был до этого компонента)
  const ruleId = draggingRuleId.value
  draggingRuleId.value = null
  dragOverFolder.value = undefined
  if (ruleId) {
    store.moveRuleToFolder(ruleId, folderId)
  }
}

// Закрытие inline-форм при переключении вкладки/уходе из режима группировки;
// превью правила тоже гасим (список перестраивается — popup «завис» бы)
watch(() => [store.showTrash, searchQuery.value], () => {
  creatingFolder.value = false
  renamingFolderId.value = null
  hidePreview()
})

// Начало перетаскивания — превью скрываем, чтобы не мешало drag-and-drop
watch(draggingRuleId, (dragging) => {
  if (dragging) hidePreview()
})
</script>

<style scoped lang="scss">
.sidebar-container { display: flex; flex-direction: column; height: 100%; padding: var(--sp-2); }

.search-box {
  padding: var(--sp-3) var(--sp-4);
  border-bottom: 1px solid var(--border);

  input {
    width: 100%; padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--input-border); border-radius: 6px;
    outline: none; font-size: 13px;
    background-color: var(--input-bg);
    color: var(--text-main); transition: all 0.2s;

    &:focus { border-color: var(--accent); box-shadow: 0 0 0 2px rgba(0, 120, 212, 0.2); }
  }
}

.list-header {
  display: flex; align-items: center; padding: var(--sp-2) var(--sp-4); border-bottom: 1px solid var(--border);
  color: var(--text-muted); font-weight: 600; font-size: 11px;
  text-transform: uppercase; letter-spacing: 0.5px;
}

.add-folder-btn {
  margin-left: auto; padding: 2px var(--sp-2);
  border: 1px dashed var(--input-border); border-radius: 4px;
  background: transparent; color: var(--text-muted);
  font-size: 10px; text-transform: none; letter-spacing: 0;
  cursor: pointer;

  &:hover { border-color: var(--accent); color: var(--accent); }
}

.folder-create-row {
  padding: 6px var(--sp-4);

  input {
    width: 100%; padding: 6px 10px;
    border: 1px solid var(--accent); border-radius: 4px;
    outline: none; font-size: 12px;
    background-color: var(--input-bg); color: var(--text-main);

    &.error { border-color: #d13438; }
  }
}

.shortcuts-list { flex: 1; overflow-y: auto; }

.folder-group {
  border-bottom: 1px solid var(--border);

  &.drop-target { background-color: var(--accent-soft); }
}

.folder-header {
  display: flex; align-items: center; gap: 6px;
  padding: var(--sp-2) var(--sp-3) var(--sp-2) var(--sp-2);
  cursor: pointer; user-select: none;
  color: var(--text-main); font-size: 12px; font-weight: 600;
  background-color: color-mix(in srgb, var(--hover-bg) 55%, transparent);

  &:hover .folder-actions { opacity: 1; }

  &.none-folder {
    font-weight: 500; color: var(--text-muted);
    background-color: transparent;
    cursor: pointer;
  }
}

.folder-arrow { width: 12px; flex-shrink: 0; color: var(--text-muted); font-size: 10px; }
.folder-name { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.folder-count {
  flex-shrink: 0; padding: 0 6px; border-radius: 8px;
  background-color: var(--bg-base); color: var(--text-muted);
  font-size: 10px; font-weight: 500;
}

.folder-actions {
  display: flex; gap: 2px; flex-shrink: 0;
  opacity: 0; transition: opacity var(--t-fast);
}

.folder-action-btn {
  width: 20px; height: 20px; padding: 0;
  display: flex; align-items: center; justify-content: center;
  border: none; border-radius: 4px;
  background: transparent; color: var(--text-muted);
  font-size: 11px; cursor: pointer;

  &:hover { background-color: var(--hover-bg); color: var(--text-main); }
  &.danger:hover { background-color: rgba(209, 52, 56, 0.12); color: #d13438; }
}

.folder-rename-input {
  flex: 1; min-width: 0; padding: 3px 8px;
  border: 1px solid var(--accent); border-radius: 4px;
  font-size: 12px; outline: none;
  background-color: var(--input-bg); color: var(--text-main);
}

.list-item {
  display: flex; padding: var(--sp-2) var(--sp-4); cursor: pointer;
  border-bottom: 1px solid var(--border); color: var(--text-main);
  font-size: 13px; transition: background-color 0.1s; user-select: none;

  &:hover:not(.active) { background-color: var(--hover-bg); }
  &.active {
    background-color: var(--accent); color: #ffffff;
    border-bottom-color: var(--accent);
  }

  .folder-group & { padding-left: 26px; }
}

.col-shortcut { width: 80px; flex-shrink: 0; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.col-desc { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

.folder-badge {
  display: inline-block; margin-left: 6px; padding: 0 6px;
  border-radius: 8px; border: 1px solid var(--border);
  font-size: 10px; color: var(--text-muted);
  vertical-align: middle;
}

/* Бейдж числа вариантов (карточка правила, IDEAS.md §3) */
.variant-badge {
  display: inline-block; margin-left: 6px; padding: 0 5px;
  border-radius: 8px;
  font-size: 10px; font-weight: 600;
  color: var(--accent);
  border: 1px solid var(--accent);
  vertical-align: middle;
}

/* На активной (акцентной) строке бейджи должны читаться */
.list-item.active {
  .folder-badge { border-color: rgba(255, 255, 255, 0.6); color: rgba(255, 255, 255, 0.85); }
  .variant-badge { border-color: rgba(255, 255, 255, 0.8); color: #fff; }
}

.empty-list {
  padding: var(--sp-5) var(--sp-4); text-align: center; font-size: 12px; color: var(--text-muted);
  display: flex; flex-direction: column; align-items: center; gap: var(--sp-3);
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
.tabs {
  display: flex; gap: var(--sp-2); margin-top: var(--sp-2);
  button {
    flex: 1; padding: 6px 0; border: none; background: var(--bg-base); cursor: pointer;
    font-size: 12px; color: var(--text-muted); border-radius: 4px; transition: all 0.2s;
    &:hover { background: var(--hover-bg); }
    &.active { background: var(--accent); color: #fff; font-weight: 500; }
  }
}

/* Карточка правила: popup-превью (Teleport на body — scoped-атрибут
   сохраняется на элементе, стили применяются) */
.rule-preview {
  position: fixed;
  z-index: 3000;
  width: 320px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background-color: var(--bg-panel);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.22);
  pointer-events: none; /* не перехватывает мышь — иначе mouseleave мигает */
  user-select: none;

  .preview-trigger {
    font-size: 12px; font-weight: 700; color: var(--accent);
    margin-bottom: 2px;
  }
  .preview-desc {
    font-size: 11px; color: var(--text-muted); margin-bottom: 6px;
  }
  .preview-body {
    font-size: 12px; color: var(--text-main); line-height: 1.45;
    white-space: pre-wrap; word-break: break-word;
  }
  .preview-more {
    margin-top: 6px; font-size: 10px; color: var(--text-muted);
    text-transform: uppercase; letter-spacing: 0.5px;
  }
}
</style>
