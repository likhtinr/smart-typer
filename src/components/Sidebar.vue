<template>
  <div class="sidebar-container">

    <div class="search-box">
      <input type="text" v-model="searchQuery" placeholder="Поиск сокращения..." />
    </div>
    <!-- НОВЫЕ ВКЛАДКИ -->
    <div class="tabs">
      <button :class="{ active: !store.showTrash }" @click="store.showTrash = false; store.activeId = null">Активные</button>
      <button :class="{ active: store.showTrash }" @click="store.showTrash = true; store.activeId = null">Корзина</button>
    </div>

    <div class="list-header">
      <span class="col-shortcut">Триггер</span>
      <span class="col-desc">Описание</span>
    </div>

    <div class="shortcuts-list">
      <div
          class="list-item"
          v-for="item in filteredItems"
          :key="item.id"
          :class="{ active: item.id === store.activeId }"
          @click="store.activeId = item.id"
      >
        <span class="col-shortcut">{{ item.activation !== 'none' ? item.activation : '' }}{{ item.trigger }}</span>
        <span class="col-desc">{{ item.description }}</span>
      </div>
    </div>

  </div>
</template>

<script setup lang="ts">
import { ref, computed } from 'vue'
import { store } from '../store'

const searchQuery = ref('')

const filteredItems = computed(() => {
  const query = (searchQuery.value || '').toLowerCase()
  return (store.shortcuts || []).filter(item => {
    // Показывать активные или корзину?
    const isTrashMatch = store.showTrash ? item.isDeleted : !item.isDeleted;
    if (!isTrashMatch) return false;

    const desc = (item.description || '').toLowerCase()
    const trig = (item.trigger || '').toLowerCase()
    return desc.includes(query) || trig.includes(query)
  })
})
</script>

<style scoped lang="scss">
.sidebar-container { display: flex; flex-direction: column; height: 100%; padding: 10px;}

.search-box {
  padding: 12px 16px;
  border-bottom: 1px solid var(--border);

  input {
    width: 100%; padding: 8px 12px;
    border: 1px solid var(--input-border); border-radius: 6px;
    outline: none; font-size: 13px;
    background-color: var(--input-bg);
    color: var(--text-main); transition: all 0.2s;

    &:focus { border-color: var(--accent); box-shadow: 0 0 0 2px rgba(0, 120, 212, 0.2); }
  }
}

.list-header {
  display: flex; padding: 8px 16px; border-bottom: 1px solid var(--border);
  color: var(--text-muted); font-weight: 600; font-size: 11px;
  text-transform: uppercase; letter-spacing: 0.5px;
}

.shortcuts-list { flex: 1; overflow-y: auto; }
.list-item {
  display: flex; padding: 10px 16px; cursor: pointer;
  border-bottom: 1px solid var(--border); color: var(--text-main);
  font-size: 13px; transition: background-color 0.1s; user-select: none;

  &:hover:not(.active) { background-color: var(--hover-bg); }
  &.active {
    background-color: var(--accent); color: #ffffff;
    border-bottom-color: var(--accent);
  }
}

.col-shortcut { width: 80px; flex-shrink: 0; font-weight: 500; }
.col-desc { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.tabs {
  display: flex; gap: 8px; margin-top: 10px;
  button {
    flex: 1; padding: 6px 0; border: none; background: var(--bg-base); cursor: pointer;
    font-size: 12px; color: var(--text-muted); border-radius: 4px; transition: all 0.2s;
    &:hover { background: var(--hover-bg); }
    &.active { background: var(--accent); color: #fff; font-weight: 500; }
  }
}
</style>