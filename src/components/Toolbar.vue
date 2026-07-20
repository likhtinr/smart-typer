<template>
  <div class="toolbar-content" @click.stop>
    <div class="menu-bar">
      <div class="menu-item" @click="toggleMenu('file')">Файл
        <div class="dropdown" v-show="activeMenu === 'file'">
          <div class="dropdown-item" @click="store.togglePause()">
            {{ store.isPaused ? '▶ Возобновить работу' : '⏸ Приостановить' }}
          </div>
          <div class="dropdown-item" @click="hideWindow">Свернуть в трей</div>
        </div>
      </div>

      <div class="menu-item disabled">Правка</div>

      <div class="menu-item" @click="toggleMenu('settings')">Настройки
        <div class="dropdown" v-show="activeMenu === 'settings'">
          <div class="dropdown-header">Тема оформления</div>
          <div class="dropdown-item" @click="setTheme('light')">Светлая <span v-if="store.theme==='light'">✓</span></div>
          <div class="dropdown-item" @click="setTheme('dark')">Темная <span v-if="store.theme==='dark'">✓</span></div>
          <div class="dropdown-item" @click="setTheme('system')">Системная <span v-if="store.theme==='system'">✓</span></div>

          <!-- ДОБАВЛЕНО: Разделитель и кнопка обновления -->
          <div class="dropdown-divider"></div>
          <div class="dropdown-item" @click="openUpdateModal">Проверить обновления...</div>
        </div>
      </div>
    </div>

    <div class="actions">
      <span class="action-btn" @click="store.addShortcut()">+ Новое сокращение</span>

      <span
          class="action-btn text-danger"
          v-if="store.activeShortcut && !store.activeShortcut.isDeleted"
          @click="deleteActiveShortcut"
      >
        Удалить
      </span>
    </div>

    <!-- ДОБАВЛЕНО: Компонент модального окна -->
    <UpdateModal :isOpen="showUpdateModal" @close="showUpdateModal = false" />
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
import { store } from '../store'
import { invoke } from '@tauri-apps/api/core'
// ДОБАВЛЕНО: Импорт компонента
import UpdateModal from './UpdateModal.vue'

const activeMenu = ref<string | null>(null)
// ДОБАВЛЕНО: Переменная состояния для модального окна
const showUpdateModal = ref(false)

const toggleMenu = (menu: string) => {
  activeMenu.value = activeMenu.value === menu ? null : menu
}

const setTheme = (theme: 'light' | 'dark' | 'system') => {
  store.theme = theme
  activeMenu.value = null
}

// ДОБАВЛЕНО: Функция открытия окна
const openUpdateModal = () => {
  showUpdateModal.value = true
  activeMenu.value = null // Скрываем меню настроек
}

const hideWindow = async () => {
  activeMenu.value = null;
  await invoke('hide_window');
}

const deleteActiveShortcut = () => {
  if (store.activeShortcut) {
    store.activeShortcut.isDeleted = true;
    store.activeId = null;
  }
}

const closeAll = () => activeMenu.value = null
onMounted(() => document.addEventListener('click', closeAll))
onUnmounted(() => document.removeEventListener('click', closeAll))
</script>

<style scoped lang="scss">
.toolbar-content {
  padding: 10px 16px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  position: relative;
}
.menu-bar {
  display: flex;
  gap: 16px;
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
  border-radius: 6px;
  box-shadow: 0 4px 12px rgba(0,0,0,0.1);
  min-width: 160px;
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
  transition: background 0.1s;
  &:hover { background-color: var(--hover-bg); }
}

/* ДОБАВЛЕНО: Стиль для разделителя */
.dropdown-divider {
  height: 1px;
  background-color: var(--border);
  margin: 4px 0;
}

.actions { font-weight: 500; font-size: 13px; display: flex; gap: 16px; }
.action-btn { cursor: pointer; color: var(--text-main); transition: color 0.15s; }
.action-btn:hover { color: var(--accent); }
.text-danger:hover { color: #d13438; }
</style>