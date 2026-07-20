<template>
  <div v-if="isOpen" class="modal-overlay" @click.self="closeModal">
    <div class="modal-content">
      <h3>Обновление программы</h3>

      <p v-if="statusMessage" class="status-text">{{ statusMessage }}</p>

      <div class="actions">
        <button
            @click="handleCheckUpdate"
            :disabled="isChecking || isDownloading"
            class="primary-btn"
        >
          {{ buttonText }}
        </button>
        <button @click="closeModal" class="secondary-btn">Закрыть</button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed } from 'vue';
import { check } from '@tauri-apps/plugin-updater';

defineProps<{ isOpen: boolean }>();
const emit = defineEmits(['close']);

const isChecking = ref(false);
const isDownloading = ref(false);
const statusMessage = ref('Нажмите кнопку, чтобы проверить наличие новых версий.');

const buttonText = computed(() => {
  if (isChecking.value) return 'Проверка...';
  if (isDownloading.value) return 'Скачивание...';
  return 'Проверить';
});

function closeModal() {
  // Сбрасываем стейт при закрытии (если не идет скачивание)
  if (!isDownloading.value) {
    statusMessage.value = 'Нажмите кнопку, чтобы проверить наличие новых версий.';
    emit('close');
  }
}

async function handleCheckUpdate() {
  try {
    isChecking.value = true;
    statusMessage.value = 'Подключение к серверу...';

    const update = await check();

    if (update) {
      isChecking.value = false;
      isDownloading.value = true;
      statusMessage.value = `Найдена версия ${update.version}. Идет загрузка и установка...`;

      await update.downloadAndInstall();

      isDownloading.value = false;
      statusMessage.value = 'Успешно! Перезапустите программу для применения обновления.';
    } else {
      isChecking.value = false;
      statusMessage.value = 'У вас установлена самая актуальная версия.';
    }
  } catch (error) {
    console.error(error);
    isChecking.value = false;
    isDownloading.value = false;
    statusMessage.value = 'Ошибка при проверке. Проверьте подключение к сети.';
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
  background: rgba(0, 0, 0, 0.5);
  display: flex;
  justify-content: center;
  align-items: center;
  z-index: 1000;
}
.modal-content {
  background: var(--bg-color, #1e1e1e);
  padding: 20px 30px;
  border-radius: 8px;
  min-width: 300px;
  box-shadow: 0 4px 15px rgba(0,0,0,0.3);
}
.actions {
  display: flex;
  gap: 10px;
  margin-top: 20px;
  justify-content: flex-end;
}
.status-text {
  margin-top: 15px;
  font-size: 0.95em;
  color: #ccc;
}

/* Стили для кнопок */
.primary-btn, .secondary-btn {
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
  background-color: #444;
  color: #888;
  cursor: not-allowed;
}

.secondary-btn {
  background-color: #333;
  color: #e0e0e0;
}

.secondary-btn:hover {
  background-color: #444;
  color: #ffffff;
}
</style>