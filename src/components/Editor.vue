<template>
  <div class="editor-container" v-if="store.activeShortcut">

    <!-- БАННЕР КОРЗИНЫ -->
    <div class="trash-banner" v-if="store.activeShortcut.isDeleted">
      <div class="trash-text">🗑️ Это сокращение находится в корзине и не работает при вводе.</div>
      <div class="trash-actions">
        <button class="restore-btn" @click="store.activeShortcut.isDeleted = false; store.showTrash = false;">Восстановить</button>
        <button class="hard-delete-btn" @click="hardDelete">Удалить навсегда</button>
      </div>
    </div>

    <!-- Оборачиваем старое содержимое редактора, чтобы скрыть его, если правило удалено -->
    <div v-else class="editor-content-wrapper" style="display: flex; flex-direction: column; gap: 20px;">
      <!-- ЗДЕСЬ ВЕСЬ ВАШ СТАРЫЙ КОД РЕДАКТОРА (от .section-title до .test-section) -->
    </div>

    <div class="section-title">Редактирование сокращения</div>

    <div class="form-row">
      <div class="form-group">
        <label>Сокращение:</label>
        <input type="text" v-model="store.activeShortcut.trigger" maxlength="100"/>
      </div>
      <div class="form-group">
        <label>Описание:</label>
        <input type="text" v-model="store.activeShortcut.description" maxlength="200"/>
      </div>
    </div>

    <div class="form-group">
      <div class="textarea-header">
        <label>Развернуть в (рандомный выбор из {{ store.activeShortcut.contents.length }} фраз):</label>
        <div class="textarea-tools">
          <button @click="store.activeShortcut.contents.push('')" title="Добавить новую фразу"><b>+ Вариант</b></button>
        </div>
      </div>

      <div
          v-for="(_, index) in (store.activeShortcut.contents || [])"
          :key="index"
          class="textarea-wrapper"
      >
        <textarea
            v-model="store.activeShortcut.contents[index]"
            rows="5"
            placeholder="Введите текст (максимум 5000 символов)..."
            maxlength="5000"
            class="content-textarea"
        ></textarea>
        <button
            v-if="(store.activeShortcut.contents?.length || 0) > 1"
            @click="promptDeleteVariant(index)"
            class="delete-variant-btn"
            title="Удалить вариант"
        >
          <!-- Аккуратный SVG-крестик -->
          <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
            <line x1="18" y1="6" x2="6" y2="18"></line>
            <line x1="6" y1="6" x2="18" y2="18"></line>
          </svg>
        </button>
    </div>
  </div>
    <div class="settings-grid">
      <div class="checkbox-group">
        <label class="checkbox-label">
          <input type="checkbox" v-model="store.activeShortcut.addSpace" />
          <span>Добавлять пробел после вставки</span>
        </label>
        <label class="checkbox-label">
          <input type="checkbox" v-model="store.activeShortcut.matchCase" />
          <span>Учитывать регистр</span>
        </label>
        <label class="checkbox-label">
          <input type="checkbox" v-model="store.activeShortcut.useEverywhere" />
          <span>Использовать везде (в том числе в полях ввода)</span>
        </label>
      </div>

      <div class="select-group">
        <div class="inline-form-group">
          <label>Метод активации:</label>
          <select v-model="store.activeShortcut.activation">
            <option value=";">Точка с запятой (;)</option>
            <option value="!">Восклицательный знак (!)</option>
            <option value="none">Сразу после ввода</option>
          </select>
        </div>
        <div class="inline-form-group">
          <label>Задержка (мс):</label>
          <input type="number" v-model.number="store.activeShortcut.delay" min="0" step="10" />
        </div>
      </div>
    </div>

    <div class="test-section">
      <div class="section-title">Пример использования</div>
      <div class="test-row">
        <span>Введите сокращение:</span>
        <!-- Привязываем v-model, подсказку placeholder и нажатие Enter -->
        <input
            type="text"
            :placeholder="expectedTrigger"
            class="test-input"
            v-model="testInput"
            @keyup.enter="runTest"
            maxlength="100"
        />
        <span>&rarr; Результат:</span>
        <button class="test-btn" @click="runTest">Тест вставки</button>
      </div>
      <!-- Выводим результат -->
      <div class="test-output" :class="{ 'error': testOutput.includes('❌'), 'success': testOutput.includes('✅') }">
        {{ testOutput }}
      </div>
    </div>

  </div>

  <div v-else class="empty-state">
    Выберите или создайте сокращение слева
  </div>

  <!-- КАСТОМНОЕ МОДАЛЬНОЕ ОКНО ПОДТВЕРЖДЕНИЯ -->
  <div class="modal-overlay" v-if="variantToDelete !== null">
    <div class="modal-content">
      <div class="modal-text">Удалить этот вариант ответа?</div>
      <div class="modal-actions">
        <button class="modal-cancel-btn" @click="cancelDeleteVariant">Отмена</button>
        <button class="modal-delete-btn" @click="confirmDeleteVariant">Удалить</button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, watch } from 'vue'
import { store } from '../store'


// НОВАЯ ФУНКЦИЯ УДАЛЕНИЯ С ПОДТВЕРЖДЕНИЕМ
// --- ЛОГИКА КАСТОМНОГО МОДАЛЬНОГО ОКНА ---
// Храним индекс варианта, который собираемся удалить. Если null — окно закрыто.
const variantToDelete = ref<number | null>(null)

// Открываем модалку
const promptDeleteVariant = (index: number) => {
  variantToDelete.value = index;
}

// Подтверждаем удаление (кнопка "Удалить")
const confirmDeleteVariant = () => {
  if (variantToDelete.value !== null) {
    store.activeShortcut.contents.splice(variantToDelete.value, 1);
    variantToDelete.value = null; // Закрываем окно
  }
}

// Отменяем удаление (кнопка "Отмена")
const cancelDeleteVariant = () => {
  variantToDelete.value = null;
}

const testInput = ref('')
const testOutput = ref('Здесь появится результат...')

// Автоматически вычисляем, как должно выглядеть сокращение с активатором
const expectedTrigger = computed(() => {
  const rule = store.activeShortcut;
  if (!rule) return '';
  if (rule.activation === ';') return ';' + rule.trigger;
  if (rule.activation === '!') return '!' + rule.trigger;
  return rule.trigger;
});

// Функция проверки и симуляции вставки
const runTest = () => {
  const rule = store.activeShortcut;
  if (!rule || !rule.contents || rule.contents.length === 0) {
    testOutput.value = 'Сначала добавьте варианты текста для подмены.';
    return;
  }

  const expected = expectedTrigger.value;
  const actual = testInput.value.trim();

  // Проверяем совпадение с учетом настройки регистра
  let isMatch = false;
  if (rule.matchCase) {
    isMatch = (expected === actual);
  } else {
    isMatch = (expected.toLowerCase() === actual.toLowerCase());
  }

  if (isMatch) {
    // Выбираем случайную фразу, как это делает Rust
    const randomIndex = Math.floor(Math.random() * rule.contents.length);
    let result = rule.contents[randomIndex];

    // Добавляем пробел, если стоит галочка (символ нижнего подчеркивания чисто для визуализации в тесте)
    if (rule.addSpace) {
      result += ' ';
    }

    testOutput.value = `✅ Результат: ${result}`;
  } else {
    testOutput.value = `❌ Ошибка. Введите точное сокращение: ${expected}`;
  }
}

// Очищаем тестовые поля при переключении на другое правило в сайдбаре
watch(() => store.activeId, () => {
  testInput.value = '';
  testOutput.value = 'Здесь появится результат...';
});

const hardDelete = () => {
  if (confirm('Вы уверены, что хотите удалить это сокращение навсегда?')) {
    store.shortcuts = store.shortcuts.filter(s => s.id !== store.activeId);
    store.activeId = null;
  }
}

</script>

<style scoped lang="scss">
.editor-container {
  display: flex;
  flex-direction: column;
  gap: 20px;
  padding: 15px;
  box-sizing: border-box;
  overflow-y: auto;
  width: 100%; /* ВОТ ОН, ФИКС ДЛЯ РАСТЯГИВАНИЯ */
}

.empty-state {
  display: flex; align-items: center; justify-content: center;
  height: 100%; color: var(--text-muted); font-size: 14px;
  padding: 20px;
}

.section-title { font-weight: 600; font-size: 14px; color: var(--text-main); margin-bottom: -10px; }
.form-row { display: grid; grid-template-columns: 1fr 2fr; gap: 16px; }
.form-group { display: flex; flex-direction: column; gap: 6px; }
label { font-size: 13px; color: var(--text-muted); }

input[type="text"], textarea, select, input[type="number"] {
  padding: 8px 12px;
  border: 1px solid var(--input-border);
  border-radius: 4px;
  font-family: inherit;
  font-size: 13px;
  outline: none;
  width: 100%;
  background-color: var(--input-bg);
  color: var(--text-main);
  transition: border-color 0.2s;

  &:focus { border-color: var(--accent); }
}

textarea {
  resize: vertical;
  min-height: 110px;
  max-height: 400px;
  line-height: 1.5; }

.textarea-header { display: flex; justify-content: space-between; align-items: flex-end; }
.textarea-tools button {
  background: var(--bg-sidebar); border: 1px solid var(--input-border);
  color: var(--text-main); border-radius: 4px; padding: 4px 10px; cursor: pointer;
  &:hover { background: var(--hover-bg); }
}

.settings-grid {
  display: grid; grid-template-columns: 1fr 1fr; gap: 20px;
  background-color: var(--bg-sidebar); padding: 16px;
  border-radius: 6px; border: 1px solid var(--border);
}

.checkbox-group { display: flex; flex-direction: column; gap: 10px; }
.checkbox-label {
  display: flex; align-items: center; gap: 8px; font-size: 13px;
  cursor: pointer; color: var(--text-main);
}
.select-group { display: flex; flex-direction: column; gap: 12px; }
.inline-form-group { display: grid; grid-template-columns: 140px 1fr; align-items: center; gap: 10px; font-size: 13px; }

.test-section { margin-top: 10px; border-top: 1px solid var(--border); padding-top: 20px; display: flex; flex-direction: column; gap: 12px; }
.test-row { display: flex; align-items: center; gap: 12px; font-size: 13px; color: var(--text-main); }
.test-input { width: 120px; }
.test-btn {
  padding: 6px 16px; background-color: var(--bg-sidebar);
  border: 1px solid var(--input-border); color: var(--text-main);
  border-radius: 4px; cursor: pointer; margin-left: auto;
  &:hover { background-color: var(--hover-bg); }
}
.test-output {
  background-color: var(--bg-sidebar); border: 1px dashed var(--input-border);
  padding: 12px; border-radius: 4px; min-height: 60px; font-size: 13px; color: var(--text-muted);
}

.test-output {
  background-color: var(--bg-sidebar);
  border: 1px dashed var(--input-border);
  padding: 12px;
  border-radius: 4px;
  min-height: 45px;
  font-size: 13px;
  color: var(--text-muted);
  transition: all 0.2s ease;

  &.success {
    color: #107c41; /* Зеленый текст */
    border-color: #107c41;
    background-color: rgba(16, 124, 65, 0.05);
  }

  &.error {
    color: #d13438; /* Красный текст */
    border-color: #d13438;
    background-color: rgba(209, 52, 56, 0.05);
  }
}

/* --- Новые стили для поля ответа и кнопки удаления --- */

.textarea-wrapper {
  position: relative;
  margin-bottom: 10px;
}

.content-textarea {
  /* Задаем правый отступ в 36px, чтобы текст переносился до того, как "врежется" в кнопку */
  padding-right: 36px !important;
}

.delete-variant-btn {
  position: absolute;
  top: 8px;
  right: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  padding: 0;
  background: transparent;
  border: none;
  color: var(--text-muted);
  border-radius: 4px;
  cursor: pointer;
  transition: all 0.2s ease;
  outline: none;

  &:hover {
    background-color: rgba(209, 52, 56, 0.1);
    color: #d13438; /* Нативный красный цвет при наведении */
  }
}

.trash-banner {
  background-color: rgba(209, 52, 56, 0.1); border: 1px dashed #d13438;
  padding: 16px; border-radius: 6px; display: flex; flex-direction: column; gap: 12px;
}
.trash-text { color: #d13438; font-weight: 500; font-size: 13px; }
.trash-actions { display: flex; gap: 10px; }
.trash-actions button { padding: 6px 16px; border-radius: 4px; font-size: 13px; cursor: pointer; border: none; font-weight: 500;}
.restore-btn { background-color: var(--accent); color: white; }
.hard-delete-btn { background-color: transparent; color: #d13438; border: 1px solid #d13438; }
.hard-delete-btn:hover { background-color: #d13438; color: white; }

/* --- СТИЛИ МОДАЛЬНОГО ОКНА --- */
.modal-overlay {
  position: fixed;
  top: 0; left: 0; right: 0; bottom: 0;
  background-color: rgba(0, 0, 0, 0.4); /* Полупрозрачный темный фон */
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 1000; /* Поверх всего интерфейса */
  backdrop-filter: blur(2px); /* Легкое размытие заднего фона */
}

.modal-content {
  background-color: var(--bg-sidebar);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 24px;
  width: 320px;
  text-align: center;
  box-shadow: 0 10px 25px rgba(0, 0, 0, 0.2);
}

.modal-text {
  color: var(--text-main);
  font-size: 15px;
  font-weight: 500;
  margin-bottom: 24px;
}

.modal-actions {
  display: flex;
  justify-content: center;
  gap: 12px;
}

.modal-actions button {
  padding: 8px 16px;
  border-radius: 6px;
  font-size: 13px;
  cursor: pointer;
  border: none;
  font-weight: 500;
  transition: all 0.2s;
}

.modal-cancel-btn {
  background-color: transparent;
  color: var(--text-main);
  border: 1px solid var(--input-border);
}

.modal-cancel-btn:hover {
  background-color: var(--hover-bg);
}

.modal-delete-btn {
  background-color: #d13438;
  color: white;
}

.modal-delete-btn:hover {
  background-color: #b92b2f;
}
</style>