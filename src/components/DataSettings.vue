<template>
  <Teleport to="body">
    <dialog ref="panel" class="data-panel" @cancel.prevent="close">
      <h2>{{ t('data.' + mode) }}</h2>
      <p v-if="error" role="alert" class="warning">{{ error }}</p>
      <template v-if="mode === 'privacy' && prefs">
        <p>{{ t('data.local') }}</p>
        <p v-if="prefs.error" class="warning">{{ t('data.damaged') }} {{ prefs.error }}</p>
        <fieldset :disabled="busy || !!prefs.error">
          <label v-for="key in keys" :key="key"
            ><input type="checkbox" :checked="prefs.options[key]" @change="toggle(key, $event)" />{{
              t('data.' + key)
            }}</label
          >
        </fieldset>
        <p>{{ t('data.scope') }}</p>
        <hr />
        <label
          ><input
            type="checkbox"
            :checked="prefs.startup === true"
            :disabled="busy || prefs.startup === null"
            @change="toggle('startup', $event)"
          />{{ t('data.autostart') }}</label
        >
        <p v-if="prefs.simulation" class="warning">{{ t('data.simulation') }}</p>
        <p v-if="prefs.startupError" role="alert">{{ prefs.startupError }}</p>
      </template>
      <template v-else-if="mode !== 'privacy'">
        <p>{{ t('data.' + mode + 'Help') }}</p>
        <p v-if="saving" class="warning">{{ t('data.plain') }}</p>
        <p v-if="saving && store.shortcuts.some(r => r.screenshots?.length && (mode === 'backup' || !r.isDeleted))" class="warning">{{ t('shots.export') }}</p>
        <template v-if="review">
          <strong class="name">{{ review.filename }}</strong>
          <p>{{ t('data.count', { rules: review.rules.length, folders: review.folders }) }}</p>
          <p v-if="review.restore">
            {{
              t('data.extras', {
                variables: review.variables,
                counters: review.counters,
                stats: review.stats,
              })
            }}
          </p>
          <p v-else-if="review.skipped">{{ t('data.skipped', { n: review.skipped }) }}</p>
          <p v-if="duplicates" class="warning">{{ t('data.conflicts', { n: duplicates }) }}</p>
          <p v-if="review.access.clipboard" class="warning">{{ t('data.readClip') }}</p>
          <p v-if="review.access.environment" class="warning">{{ t('data.readEnv') }}</p>
          <p v-if="review.localNames.length" class="warning">
            {{ t('data.localNames') }} {{ review.localNames.join(', ') }}
          </p>
          <div class="list">
            <details v-for="v in review.variablePreview" :key="'var-' + v.id">
              <summary>{{ t('data.variable') }} · {{ v.name }}</summary>
              <pre>{{ v.value }}</pre>
            </details>
            <details v-for="rule in review.rules" :key="rule.id">
              <summary>
                {{ riskyIds.has(rule.id) ? '⚠ ' : '' }}{{ keyOf(rule) }} · {{ rule.description }}
                {{ rule.isDeleted ? '(' + t('data.trash') + ')' : '' }}
                <span v-if="rule.screenshots?.length"> · {{ t('shots.title') }} ({{ rule.screenshots.length }})</span>
              </summary>
              <img v-for="(shot,i) in rule.screenshots" :key="'img'+i" :src="'data:image/png;base64,'+shot" :alt="t('shots.title')+' '+(i+1)" loading="lazy" style="max-width:100%;max-height:240px" />
              <pre v-for="(value, i) in rule.contents" :key="i">{{ value }}</pre>
            </details>
          </div>
          <p>{{ t('data.snapshot') }}</p>
          <label v-if="sensitive"
            ><input type="checkbox" v-model="approved" :disabled="busy" />{{
              t('data.trust')
            }}</label
          >
          <label v-if="review.restore"
            ><input type="checkbox" v-model="replace" :disabled="busy" />{{
              t('data.replace')
            }}</label
          >
        </template>
      </template>
      <footer>
        <button :disabled="busy" @click="close">{{ t('common.close') }}</button>
        <button
          v-if="mode !== 'privacy'"
          class="primary"
          :disabled="
            busy || (!!review && ((sensitive && !approved) || (review.restore && !replace)))
          "
          @click="run"
        >
          {{
            t(
              'data.' +
                (busy
                  ? 'working'
                  : saving
                    ? 'save'
                    : !review
                      ? 'choose'
                      : review.restore
                        ? 'confirmRestore'
                        : 'add'),
            )
          }}
        </button>
      </footer>
    </dialog>
  </Teleport>
</template>
<script setup lang="ts">
import { computed, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { useI18n } from 'vue-i18n'
import { store, type ShortcutRule } from '../store'
import { storage, flushAll, applyView, type StorageView } from '../persistence'
import { checkRules, keyOf } from '../ruleChecks'
import { toast } from '../toast'
const { t } = useI18n()
type Mode = 'share' | 'backup' | 'merge' | 'restore' | 'privacy'
type Options = { clipboard: boolean; environment: boolean; stats: boolean }
type Prefs = {
  options: Options
  error: string
  simulation: boolean
  startup: boolean | null
  startupError: string
}
type Review = {
  id: string
  filename: string
  restore: boolean
  rules: ShortcutRule[]
  folders: number
  variablePreview: { id: string; name: string; value: string }[]
  localNames: string[]
  variables: number
  counters: number
  stats: number
  skipped: number
  access: { clipboard: boolean; environment: boolean }
  risky: string[]
}
const keys = ['clipboard', 'environment', 'stats'] as const
const panel = ref<HTMLDialogElement>()
const mode = ref<Mode>('privacy'),
  busy = ref(false),
  error = ref('')
const prefs = ref<Prefs | null>(null),
  review = ref<Review | null>(null)
const approved = ref(false),
  replace = ref(false)
const saving = computed(() => mode.value === 'share' || mode.value === 'backup')
const sensitive = computed(
  () =>
    !!(
      review.value?.access.clipboard ||
      review.value?.access.environment ||
      review.value?.localNames.length
    ),
)
const riskyIds = computed(() => new Set(review.value?.risky))
const duplicates = computed(() => {
  const r = review.value
  if (!r) return 0
  const issues = checkRules(r.restore ? r.rules : [...store.shortcuts, ...r.rules])
  return r.rules.filter((rule) => issues.get(rule.id)?.some((i) => i.kind === 'duplicate')).length
})
async function open(next: Mode) {
  if (busy.value || panel.value?.open) return
  mode.value = next
  error.value = ''
  review.value = null
  approved.value = false
  replace.value = false
  prefs.value = null
  panel.value?.showModal()
  if (next === 'privacy') {
    busy.value = true
    try {
      prefs.value = await invoke<Prefs>('privacy_status')
    } catch (e) {
      error.value = String(e)
    } finally {
      busy.value = false
    }
  }
}
defineExpose({ open })
function close() {
  if (busy.value) return
  const id = review.value?.id
  if (id) void invoke('cancel_import', { id }).catch((e) => toast(String(e), 'error'))
  review.value = null
  panel.value?.close()
}
async function toggle(key: keyof Options | 'startup', event: Event) {
  const p = prefs.value
  if (!p || busy.value) return
  const box = event.target as HTMLInputElement
  const enabled = box.checked
  box.checked = key === 'startup' ? !!p.startup : p.options[key]
  busy.value = true
  error.value = ''
  try {
    if (key === 'startup') p.startup = await invoke<boolean>('set_startup', { enabled })
    else {
      const options = { ...p.options, [key]: enabled }
      await invoke('set_privacy', { options })
      p.options = options
    }
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}
async function run() {
  if (busy.value || storage.locked) return
  busy.value = true
  storage.locked = true
  error.value = ''
  let done = false
  try {
    await flushAll()
    if (saving.value) {
      const path = await invoke<string>('export_data', { full: mode.value === 'backup' })
      if (path) {
        toast(t('toasts.exported', { path }), 'success', 8000)
        done = true
      }
    } else if (!review.value) {
      review.value = await invoke<Review | null>('review_import', {
        restore: mode.value === 'restore',
      })
    } else {
      const r = review.value
      const view = await invoke<StorageView>('apply_import', {
        id: r.id,
        approved: approved.value,
        replace: replace.value,
      })
      applyView(view)
      if (r.restore) window.dispatchEvent(new Event('database-restored'))
      toast(t(r.restore ? 'data.restored' : 'data.merged', { n: r.rules.length }), 'success')
      review.value = null
      done = true
    }
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
    storage.locked = false
    if (done) close()
  }
}
</script>
<style scoped>
.data-panel {
  margin: auto;
  width: min(560px, 92vw);
  max-height: 88vh;
  overflow: auto;
  padding: 22px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--bg-panel);
  color: var(--text-main);
  line-height: 1.5;
  overflow-wrap: anywhere;
  box-shadow: 0 12px 48px #0004;
}
.data-panel::backdrop {
  background: #12182466;
}
h2 {
  font-size: 19px;
  margin: 0 0 12px;
}
p,
label {
  display: block;
  margin: 10px 0;
}
fieldset {
  border: 0;
  padding: 0;
  min-width: 0;
}
input {
  margin-right: 9px;
  vertical-align: middle;
}
hr {
  border: none;
  border-top: 1px solid var(--border);
  margin: 18px 0;
}
.warning {
  padding: 9px 12px;
  background: #d990231c;
  border-left: 3px solid #d99023;
}
.list {
  max-height: 26vh;
  overflow: auto;
}
summary {
  cursor: pointer;
  padding: 6px;
  border-bottom: 1px solid var(--border);
}
pre {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  padding: 9px;
  user-select: text;
  background: #80808012;
}
footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 18px;
}
button {
  color: inherit;
  background: transparent;
  border: 1px solid var(--border);
  padding: 7px 13px;
  border-radius: 6px;
  cursor: pointer;
}
.primary {
  color: white;
  background: #0968bb;
  border-color: #0968bb;
}
button:disabled {
  opacity: 0.55;
  cursor: default;
}
</style>
