<template>
  <div class="app-container">
    <Toolbar class="toolbar" />
    <div class="main-content">
      <Sidebar class="sidebar" />
      <Editor class="editor" />
    </div>
    <StatusBar class="status-bar" />
  </div>
</template>

<script setup lang="ts">
import { watch, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event' // Импортируем прослушивание системных событий
import { store } from './store'

import Toolbar from './components/Toolbar.vue'
import Sidebar from './components/Sidebar.vue'
import Editor from './components/Editor.vue'
import StatusBar from './components/StatusBar.vue'

// Инициализация данных при старте
onMounted(async () => {
  await store.init();
  applyTheme();

  // СЛУШАЕМ ТРЕЙ: если пауза переключена из трея, обновляем переменную во Vue
  await listen<boolean>('pause-status', (event) => {
    store.isPaused = event.payload;
  });
})

// Автосохранение фраз
watch(
    () => store.shortcuts,
    async (newShortcuts) => {
      await invoke('sync_rules', { rules: JSON.stringify(newShortcuts) });
    },
    { deep: true }
)

// Логика темы оформления
const applyTheme = () => {
  localStorage.setItem('app-theme', store.theme);
  const isDark = store.theme === 'dark' ||
      (store.theme === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches);

  document.documentElement.setAttribute('data-theme', isDark ? 'dark' : 'light');
}

watch(() => store.theme, applyTheme);

window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
  if (store.theme === 'system') applyTheme();
});
</script>

<style lang="scss">
/* --- ЦВЕТОВАЯ ПАЛИТРА --- */
:root {
  --bg-base: #f5f5f5;
  --bg-panel: #ffffff;
  --bg-sidebar: #fafafa;
  --text-main: #202020;
  --text-muted: #666666;
  --border: #e0e0e0;
  --accent: #0078d4;
  --hover-bg: #f0f0f0;
  --input-bg: #ffffff;
  --input-border: #d0d0d0;
  --modal-bg: #f5f5f5;
  --bg-color: #ffffff;
  --text-color: #222222;
}

/* ТЕМНАЯ ТЕМА */
[data-theme='dark'] {
  --bg-base: #181818;
  --bg-panel: #202020;
  --bg-sidebar: #1e1e1e;
  --text-main: #e0e0e0;
  --text-muted: #a0a0a0;
  --border: #333333;
  --accent: #0078d4;
  --hover-bg: #2d2d2d;
  --input-bg: #2a2a2a;
  --input-border: #444444;
  --bg-color: #1e1e1e;
  --text-color: #e0e0e0;
  --modal-bg: #2a2a2a;
}

* { box-sizing: border-box; margin: 0; padding: 0; }

body {
  font-family: 'Segoe UI', system-ui, -apple-system, sans-serif;
  background-color: var(--bg-base);
  color: var(--text-main);
  height: 100vh;
  width: 100vw;
  overflow: hidden;
}

.app-container { display: flex; flex-direction: column; height: 100vh; }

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
  padding: 24px 32px;
  overflow-y: auto;
}

.status-bar {
  flex-shrink: 0;
  height: 28px;
  background-color: var(--bg-base);
  border-top: 1px solid var(--border);
  display: flex;
  align-items: center;
  padding: 0 16px;
  font-size: 11px;
  color: var(--text-muted);
}
</style>