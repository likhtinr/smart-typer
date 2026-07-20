<template>
  <div class="status-bar">
    <div :class="['status-indicator', { 'paused': store.isPaused }]">
      {{ store.isPaused ? '⏸ Пауза' : '● Активно' }}
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { store } from '../store'


let unlisten: any;

onMounted(async () => {
  // Подписываемся на событие из Rust
  unlisten = await listen<boolean>('pause-status', (event) => {
    store.isPaused = event.payload;
  });
})

onUnmounted(() => {
  if (unlisten) unlisten(); // Обязательно отписываемся при уничтожении компонента
})
</script>

<style scoped>
.status-bar { display: flex; align-items: center; padding: 20px 10px; font-size: 12px; }
.status-indicator { padding: 4px 8px; border-radius: 4px; color: white; background: green; }
.status-indicator.paused { background: orange; }
</style>