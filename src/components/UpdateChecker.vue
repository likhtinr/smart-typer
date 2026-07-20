<template>
  <div class="update-wrapper">
    <button
        @click="handleCheckUpdate"
        :disabled="isChecking || isDownloading"
        class="update-btn"
    >
      {{ buttonText }}
    </button>

    <p v-if="statusMessage" class="status-text">{{ statusMessage }}</p>
  </div>
</template>

<script setup lang="ts">
import { ref, computed } from 'vue';
import { check } from '@tauri-apps/plugin-updater';

// Состояния интерфейса
const isChecking = ref(false);
const isDownloading = ref(false);
const statusMessage = ref('');

// Динамический текст кнопки
const buttonText = computed(() => {
  if (isChecking.value) return 'Проверка...';
  if (isDownloading.value) return 'Скачивание...';
  return 'Проверить обновления';
});

async function handleCheckUpdate() {
  try {
    isChecking.value = true;
    statusMessage.value = '';

    // Обращаемся к плагину Tauri для проверки манифеста на сервере
    const update = await check();

    if (update) {
      // Обновление найдено
      isChecking.value = false;
      isDownloading.value = true;
      statusMessage.value = `Найдена версия ${update.version}. Идет загрузка...`;

      // Запускаем скачивание и тихую установку новой версии
      await update.downloadAndInstall();

      isDownloading.value = false;
      statusMessage.value = 'Обновление успешно установлено! Пожалуйста, перезапустите программу.';

    } else {
      // Обновлений нет
      isChecking.value = false;
      statusMessage.value = 'У вас установлена самая актуальная версия.';
    }
  } catch (error) {
    // Обработка ошибок (например, нет интернета или недоступен сервер)
    console.error('Ошибка обновления:', error);
    isChecking.value = false;
    isDownloading.value = false;
    statusMessage.value = 'Не удалось проверить обновления. Проверьте подключение к сети.';
  }
}
</script>

<style scoped>
.update-wrapper {
  display: flex;
  flex-direction: column;
  gap: 10px;
  align-items: flex-start;
}
.update-btn {
  padding: 8px 16px;
  cursor: pointer;
}
.update-btn:disabled {
  cursor: not-allowed;
  opacity: 0.7;
}
.status-text {
  font-size: 0.9em;
  color: #666;
}
</style>