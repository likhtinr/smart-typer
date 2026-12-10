// Онбординг-мастер (IDEAS.md §3 «Первый запуск и доверие»): показывается
// один раз при первом запуске после установки/обновления до версии с мастером.
// Флаг — localStorage `onboarding-seen` (главное окно). Повторный запуск —
// из меню «Настройки → Первые шаги…» (всегда доступен).

export const ONBOARDING_KEY = 'onboarding-seen'

/** Показать ли мастер при старте: флаг ещё не выставлен. */
export function shouldShowOnboarding(): boolean {
  return !localStorage.getItem(ONBOARDING_KEY)
}

/** Мастер просмотрен (или пропущен) — больше автоматически не показываем. */
export function markOnboardingSeen() {
  localStorage.setItem(ONBOARDING_KEY, '1')
}
