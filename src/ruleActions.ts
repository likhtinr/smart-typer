// Общие действия над правилами, используемые из нескольких компонентов
// (Toolbar — кнопка «Удалить», Sidebar — клавиша Delete). Единая точка:
// поведение и тексты тостов не разъезжаются.

import { store, type ShortcutRule } from './store'
import { toast } from './toast'
import { i18n } from './i18n'

const t = (key: string, params?: Record<string, unknown>) =>
  i18n.global.t(key, params ?? {}) as string

/** Отправить правило в корзину с тостом «Отменить» (обратимое удаление,
 * IDEAS.md §3). Восстановление возвращает правило и делает его активным. */
export function sendRuleToTrash(rule: ShortcutRule) {
  if (rule.isDeleted) return
  rule.isDeleted = true
  if (store.activeId === rule.id) store.activeId = null
  toast(t('toasts.movedToTrash'), 'info', undefined, {
    actionLabel: t('common.undo'),
    onAction: () => {
      // За время показа тоста правило могли удалить навсегда — проверяем
      if (store.shortcuts.includes(rule)) {
        rule.isDeleted = false
        store.activeId = rule.id
      }
    },
  })
}
