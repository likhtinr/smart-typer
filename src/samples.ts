// Локализованные примеры для кнопки «Загрузить пример» в пустых состояниях.
// Примеры создаются на языке интерфейса — у нового пользователя список
// должен быть читаемым. Это обычные правила: их можно изменить/удалить.
//
// Email вынесен из i18n-сообщений: символ «@» в сообщениях vue-i18n —
// маркер linked-message, а сам адрес не переводится.

import { i18n, getStoredLocale } from './i18n'
import type { ShortcutRule, UserVar } from './store'

const t = (key: string, params?: Record<string, unknown>) =>
  i18n.global.t(key, params ?? {}) as string

const SAMPLE_EMAIL: Record<string, string> = {
  ru: 'ivan.petrov@example.com',
  en: 'john.doe@example.com',
}

/** Примеры правил для сайдбара. Триггеры — латиница (движок матчит
 * event.name по US-раскладке), текст — на языке интерфейса. */
export function sampleRules(): ShortcutRule[] {
  const locale = getStoredLocale()
  const mk = (
    trigger: string,
    description: string,
    contents: string[],
    activation: string,
    folderId: string | null = null
  ): ShortcutRule => ({
    id: crypto.randomUUID(),
    trigger,
    description,
    contents,
    activation,
    delay: 250,
    addSpace: false,
    matchCase: false,
    useEverywhere: true,
    isDeleted: false,
    folderId,
  })

  return [
    mk('eml', t('samples.rule1.desc'), [SAMPLE_EMAIL[locale]], ';'),
    mk('phone', t('samples.rule2.desc'), [t('samples.rule2.content')], ';'),
    mk('thx', t('samples.rule3.desc'), [t('samples.rule3.content')], '!'),
    mk('sig', t('samples.rule4.desc'), [t('samples.rule4.content')], ';'),
  ]
}

/** Пример пользовательской переменной (для пустого состояния менеджера). */
export function sampleVar(): UserVar {
  return {
    id: crypto.randomUUID(),
    name: t('samples.var.name'),
    value: t('samples.var.value'),
    enabled: true,
  }
}
