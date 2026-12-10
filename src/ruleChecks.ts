import { computed } from 'vue'
import { store, type ShortcutRule } from './store'

export const usable = (v: string) => !!v.trim() && !v.includes('\0')
export const keyOf = (r: ShortcutRule) =>
  (['!', ';'].includes(r.activation) ? r.activation : '') + r.trigger
type Issue = { kind: 'duplicate' | 'prefix'; other: ShortcutRule }

export function checkRules(rules: ShortcutRule[]) {
  const issues = new Map<string, Issue[]>()
  const byKey = new Map<string, ShortcutRule[]>()
  const add = (a: ShortcutRule, other: ShortcutRule, kind: Issue['kind']) => {
    const list = issues.get(a.id) ?? []
    list.push({ kind, other })
    issues.set(a.id, list)
  }
  for (const r of rules) {
    if (r.isDeleted || r.useEverywhere === false || !usable(r.trigger) || !r.contents.some(usable))
      continue
    const key = keyOf(r).toLowerCase()
    const group = byKey.get(key) ?? []
    group.push(r)
    byKey.set(key, group)
  }
  for (const group of byKey.values())
    for (const r of group) {
      let prefix = ''
      const key = keyOf(r)
      for (const char of key) {
        prefix += char
        for (const other of byKey.get(prefix.toLowerCase()) ?? []) {
          if (other === r || [...keyOf(other)].length !== [...prefix].length) continue
          if (r.matchCase && other.matchCase && keyOf(other) !== prefix) continue
          if (prefix === key) add(r, other, 'duplicate')
          else {
            add(r, other, 'prefix')
            add(other, r, 'prefix')
          }
        }
      }
    }
  return issues
}
export const issuesByRule = computed(() => checkRules(store.shortcuts))
export const conflicts = computed(() =>
  store.shortcuts.filter((r) => issuesByRule.value.get(r.id)?.some((i) => i.kind === 'duplicate')),
)
export function incomplete(text: string) {
  // Literal unknown tokens remain supported. Flag unfinished delimiters and nameless prompts.
  if (
    Array.from(text.matchAll(/\{\{\s*random:([^{}]*)\}\}/g)).some(([, raw]) => {
      const n = raw.trim()
      return !/^\+?\d+$/.test(n) || Number(n) < 1 || Number(n) > 64
    })
  )
    return true
  return (
    /\{\{|\}\}/.test(text.replace(/\{\{[^{}]*\}\}/g, '')) ||
    /\{\{\s*(?:ask:|env:)?\s*\}\}/.test(text)
  )
}
