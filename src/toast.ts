import { reactive } from 'vue'

// Тост-уведомления (IDEAS.md §3 «Повседневный UX», quick win №4):
// короткие ненавязчивые подтверждения действий вместо статус-текста
// («Сохранено ✓», «Пауза включена», отчёты импорта/экспорта).
//
// Действие (action) — кнопка внутри тоста: используется для снакбара
// «Отменить» у обратимых удалений (IDEAS.md §3: единые подтверждения —
// вместо confirm() действие сразу выполняется, тост предлагает откат).
//
// Модуль — единственный источник правды: компоненты вызывают toast(...),
// отрисовывает список Toasts.vue (подключён в App.vue, только главное окно).

export type ToastKind = 'info' | 'success' | 'error'

export interface ToastOptions {
  /** Надпись кнопки действия (например, «Отменить»). */
  actionLabel?: string
  /** Колбэк действия; после вызова тост закрывается. */
  onAction?: () => void
}

export interface ToastItem extends ToastOptions {
  id: number
  message: string
  kind: ToastKind
}

// Время жизни по типу: успех мелькает и не мешает, ошибку успевают прочитать
const DURATION: Record<ToastKind, number> = {
  info: 2200,
  success: 1800,
  error: 4500,
}

// Тост с действием живёт дольше: «Отменить» нужно успеть нажать
const ACTION_DURATION = 6000

// Лимит стека: старые тосты вытесняются, чтобы серия действий
// (например, быстрое сохранение нескольких хоткеев) не завалила экран
const MAX_TOASTS = 4

export const toasts = reactive<ToastItem[]>([])
const timers = new Map<number, ReturnType<typeof setTimeout>>()
let nextId = 1

function remove(id: number) {
  const idx = toasts.findIndex(t => t.id === id)
  if (idx !== -1) toasts.splice(idx, 1)
  const timer = timers.get(id)
  if (timer) {
    clearTimeout(timer)
    timers.delete(id)
  }
}

/** Закрыть тост досрочно (клик по тосту). */
export function dismissToast(id: number) {
  remove(id)
}

/** Показать тост. Повтор того же сообщения перезапускает существующий тост
 * (дедупликация: «Сохранено» трижды подряд не складывается в стопку).
 * Исключение — тосты с действием (снакбар «Отменить»): они НЕ дедуплицируются,
 * иначе второе удаление с тем же текстом (например, двух одинаковых вариантов)
 * затрёт onAction первого и откат станет невозможен (review R1).
 * durationMs — переопределение времени жизни (например, путь экспорта
 * нужно успеть прочитать/скопировать — показываем дольше).
 * options.actionLabel/onAction — кнопка действия (снакбар «Отменить»). */
export function toast(
  message: string,
  kind: ToastKind = 'info',
  durationMs?: number,
  options?: ToastOptions
) {
  const lifetime = durationMs ?? (options?.actionLabel ? ACTION_DURATION : DURATION[kind])
  const existing = options?.actionLabel
    ? undefined
    : toasts.find(t => t.message === message && !t.actionLabel)
  if (existing) {
    // Перезапуск на том же id: без remove+push — элемент не мигает
    // leave+enter-анимацией, обновляются только таймер и действие
    const oldTimer = timers.get(existing.id)
    if (oldTimer) clearTimeout(oldTimer)
    existing.actionLabel = options?.actionLabel
    existing.onAction = options?.onAction
    timers.set(existing.id, setTimeout(() => remove(existing.id), lifetime))
    return
  }
  while (toasts.length >= MAX_TOASTS) remove(toasts[0].id)

  const id = nextId++
  toasts.push({ id, message, kind, ...options })
  timers.set(id, setTimeout(() => remove(id), lifetime))
}

/** Клик по кнопке действия: выполняем колбэк и закрываем тост. */
export function runToastAction(id: number) {
  const t = toasts.find(x => x.id === id)
  if (!t) return
  remove(id)
  t.onAction?.()
}
