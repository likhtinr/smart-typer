<template>
  <!-- aria-live на контейнере: скринридер озвучивает новые тосты (review nit 6);
       role="status" на кликабельном элементе был бы некорректен -->
  <TransitionGroup name="toast" tag="div" class="toast-stack" aria-live="polite">
    <div
        v-for="t in toasts"
        :key="t.id"
        class="toast"
        :class="t.kind"
        :title="t.message"
        @click="onClick(t.id)"
    >
      <span class="toast-icon">{{ ICONS[t.kind] }}</span>
      <span class="toast-text">{{ t.message }}</span>
      <!-- Действие (снакбар «Отменить»): stop — клик по кнопке не закрывает
           тост как обычный, а вызывает колбэк -->
      <button
          v-if="t.actionLabel"
          class="toast-action"
          @click.stop="runToastAction(t.id)"
      >{{ t.actionLabel }}</button>
    </div>
  </TransitionGroup>
</template>

<script setup lang="ts">
import { toasts, dismissToast, runToastAction, type ToastKind } from '../toast'

const ICONS: Record<ToastKind, string> = {
  info: 'ℹ',
  success: '✓',
  error: '✕',
}

// Клик закрывает тост, но не мешает копированию текста (путь экспорта):
// если пользователь успел выделить текст — закрытие пропускаем
const onClick = (id: number) => {
  const selection = window.getSelection()?.toString() ?? ''
  if (selection.length > 0) return
  dismissToast(id)
}
</script>

<style scoped lang="scss">
/* Стек тостов: правый нижний угол, над статус-баром.
   pointer-events: none у контейнера — клики проходят мимо тостов,
   сами тосты кликабельны (досрочное закрытие). */
.toast-stack {
  position: fixed;
  right: var(--sp-4);
  bottom: var(--sp-7); /* 28px статус-бар + отступ */
  z-index: 2000; /* выше модалок (z-index: 1000) */
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: var(--sp-2);
  pointer-events: none;
}

.toast {
  pointer-events: auto;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  max-width: 360px;
  padding: var(--sp-2) var(--sp-4);
  border-radius: var(--radius-lg);
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  border-left: 3px solid var(--accent);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
  color: var(--text-main);
  font-size: 12px;
  line-height: 1.4;
  cursor: pointer;
  user-select: none;

  &.success { border-left-color: #107c41; }
  &.success .toast-icon { color: #107c41; }
  &.error { border-left-color: #d13438; }
  &.error .toast-icon { color: #d13438; }
  &.info .toast-icon { color: var(--accent); }
}

.toast-icon { flex-shrink: 0; font-weight: 700; }
.toast-text { word-break: break-word; flex: 1; }

/* Кнопка действия («Отменить»): акцентная, визуально отделена от текста */
.toast-action {
  flex-shrink: 0;
  margin-left: 4px;
  padding: 3px 10px;
  border: 1px solid var(--accent);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--accent);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;

  &:hover { background-color: var(--accent); color: var(--accent-contrast); }
}

/* Анимация появления/исчезновения: slide-in справа, схлопывание при уходе */
.toast-enter-active { transition: all var(--t-normal); }
.toast-leave-active { transition: all var(--t-fast); position: absolute; right: 0; }
.toast-enter-from { opacity: 0; transform: translateX(24px); }
.toast-leave-to { opacity: 0; transform: translateX(24px); }
.toast-move { transition: transform var(--t-normal); }
</style>
