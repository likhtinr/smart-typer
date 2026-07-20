<template>
  <div v-if="isOpen" class="modal-overlay" @click.self="closeModal">
    <div class="modal-content">

      <div class="modal-header">
        <h3>Обновление программы</h3>
        <span v-if="currentVersion" class="version-badge">v{{ currentVersion }}</span>
      </div>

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
import { ref, computed, onMounted } from 'vue';
import { check } from '@tauri-apps/plugin-updater';
import { getVersion } from '@tauri-apps/api/app';

defineProps<{ isOpen: boolean }>();
const emit = defineEmits(['close']);

const currentVersion = ref('');
const isChecking = ref(false);
const isDownloading = ref(false);
const statusMessage = ref('Нажмите кнопку, чтобы проверить наличие новых версий.');

const buttonText = computed(() => {
  if (isChecking.value) return 'Проверка...';
  if (isDownloading.value) return 'Скачивание...';
  return 'Проверить';
});

// Получаем текущую версию при монтировании компонента
onMounted(async () => {
  try {
    currentVersion.value = await getVersion();
  } catch (error) {
    console.error('Не удалось получить текущую версию:', error);
  }
});

function closeModal() {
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
  box-shadow: 0 4px 15px rgba(0,0,0,0.3);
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