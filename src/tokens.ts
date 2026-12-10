// Справка по встроенным токенам шаблонов — единый источник для Editor.vue
// («Переменные в тексте») и VariablesModal.vue («Встроенные токены»),
// чтобы списки не рассинхронизировались (review F7).
//
// Локализация: описания — ключи i18n (tokenHelp.*), коды токенов — literals
// (движок Rust понимает только эти имена, они не переводятся). Функция
// builtinTokenHelp(t) возвращает готовый список для текущей локали;
// BUILTIN_TOKEN_HELP оставлен как источник кодов (порядок = порядок справки).

export interface TokenHelpItem {
  code: string;
  desc: string;
}

/** Функция перевода: совместима и с useI18n().t, и с i18n.global.t. */
export type TranslateFn = (key: string) => string

/** Коды встроенных токенов + ключи i18n описаний (tokenHelp.<key>). */
const TOKEN_HELP_DEFS: Array<{ code: string; key: string }> = [
  { code: '{{date}}', key: 'date' },
  { code: '{{time}}', key: 'time' },
  { code: '{{datetime}}', key: 'datetime' },
  { code: '{{weekday}}', key: 'weekday' },
  { code: '{{year}} / {{month}} / {{day}}', key: 'ymd' },
  { code: '{{timestamp}}', key: 'timestamp' },
  { code: '{{date: %Y-%m-%d}}', key: 'dateFmt' },
  { code: '{{date+7d}} / {{date-2w}}', key: 'dateOffset' },
  { code: '{{newline}}', key: 'newline' },
  { code: '{{clipboard}}', key: 'clipboard' },
  { code: '{{user}}', key: 'user' },
  { code: '{{env:ИМЯ}}', key: 'env' },
  { code: '{{ask:Имя}}', key: 'ask' },
  { code: '{{counter}} / {{counter:Счёт}}', key: 'counter' },
  { code: '{{random:6}}', key: 'random' },
  { code: '{{uuid}}', key: 'uuid' },
  { code: '{{cursor}}', key: 'cursor' },
];

/** Справка для текущей локали: t — функция перевода (i18n.global.t / useI18n().t). */
export function builtinTokenHelp(t: TranslateFn): TokenHelpItem[] {
  return TOKEN_HELP_DEFS.map(def => ({
    code: def.code,
    desc: t(`tokenHelp.${def.key}`),
  }));
}
