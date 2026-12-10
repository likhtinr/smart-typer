<template>
  <Transition name="modal-fade">
    <div v-if="isOpen" class="modal-overlay" @click.self="close">
      <Transition name="modal-scale" appear>
        <div class="modal-content">
          <div class="modal-header">
            <h3>{{ t('stats.title') }}</h3>
            <button class="close-btn" @click="close" :title="t('common.closeEsc')">✕</button>
          </div>

          <div v-if="loading" class="stats-loading">{{ t('common.loading') }}</div>

          <template v-else>
            <!-- Сводные карточки -->
            <div class="summary-cards">
              <div class="summary-card anim-slide-up">
                <div class="summary-value">{{ stats.totalCount }}</div>
                <div class="summary-label">{{ t('stats.totalCount') }}</div>
              </div>
              <div class="summary-card anim-slide-up" style="animation-delay: 60ms">
                <div class="summary-value">{{ formatChars(stats.totalChars) }}</div>
                <div class="summary-label">{{ t('stats.totalChars') }}</div>
              </div>
              <div class="summary-card accent anim-slide-up" style="animation-delay: 120ms">
                <div class="summary-value">{{ formatTime(stats.totalSeconds) }}</div>
                <div class="summary-label">{{ t('stats.totalTime') }}</div>
              </div>
            </div>

            <!-- Топ правил -->
            <div class="rules-section" v-if="stats.rules.length > 0">
              <div class="rules-header">
                <span>{{ t('stats.topRules') }}</span>
                <span class="rules-count">{{ stats.rules.length }}</span>
              </div>
              <div class="rules-list">
                <div v-for="(rule, idx) in topRules" :key="rule.id" class="rule-row anim-slide-up" :style="{ animationDelay: `${idx * 40}ms` }">
                  <span class="rule-rank">{{ idx + 1 }}</span>
                  <span class="rule-trigger mono" :title="rule.trigger">{{ rule.trigger || '—' }}</span>
                  <span class="rule-desc" :title="rule.description">{{ rule.description || '' }}</span>
                  <span class="rule-count">{{ rule.count }}×</span>
                  <span class="rule-chars">{{ formatChars(rule.chars) }}</span>
                </div>
              </div>
            </div>

            <div v-else class="stats-empty">
              {{ t('stats.empty') }}
            </div>

            <div class="stats-footer">
              <span class="stats-note">{{ t('stats.note') }}</span>
              <button class="reset-btn" @click="resetStats" :disabled="stats.totalCount === 0">{{ t('stats.reset') }}</button>
            </div>
          </template>
        </div>
      </Transition>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { ref, computed, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { useI18n } from 'vue-i18n'

const { t, locale } = useI18n()

interface RuleStatOut {
  id: string
  trigger: string
  description: string
  count: number
  chars: number
}

interface StatsPayload {
  totalCount: number
  totalChars: number
  totalSeconds: number
  rules: RuleStatOut[]
}

const props = defineProps<{ isOpen: boolean }>()
const emit = defineEmits(['close'])

const close = () => emit('close')

const loading = ref(false)
const stats = ref<StatsPayload>({ totalCount: 0, totalChars: 0, totalSeconds: 0, rules: [] })

const topRules = computed(() => stats.value.rules.slice(0, 12))

async function loadStats() {
  loading.value = true
  try {
    stats.value = await invoke<StatsPayload>('get_stats')
  } catch (e) {
    console.error('Не удалось загрузить статистику:', e)
  } finally {
    loading.value = false
  }
}

async function resetStats() {
  if (!confirm(t('stats.resetConfirm'))) return
  try{await invoke('reset_stats');await loadStats()}catch(e){window.alert(String(e))}
}

function formatChars(n: number): string {
  if (n >= 1_000_000) return (n / 1_000_000).toFixed(1).replace('.', ',') + ' ' + t('stats.million')
  if (n >= 10_000) return Math.round(n / 1000) + ' ' + t('stats.thousand')
  return n.toLocaleString(localeNum.value)
}

// Числовой формат зависит от языка интерфейса (разделители тысяч)
const localeNum = computed(() => (locale.value === 'en' ? 'en-US' : 'ru-RU'))

function formatTime(totalSeconds: number): string {
  if (totalSeconds < 60) return t('stats.seconds', { n: totalSeconds })
  const minutes = Math.floor(totalSeconds / 60)
  if (minutes < 60) return t('stats.minutes', { n: minutes })
  const hours = Math.floor(minutes / 60)
  const restMin = minutes % 60
  if (hours < 48) return restMin > 0 ? t('stats.hoursMinutes', { h: hours, m: restMin }) : t('stats.hours', { n: hours })
  const days = Math.floor(hours / 24)
  return t('stats.days', { n: days })
}

watch(() => props.isOpen, (open) => {
  if (open) loadStats()
})
</script>

<style scoped lang="scss">
.modal-overlay {
  position: fixed;
  inset: 0;
  background-color: rgba(0, 0, 0, 0.4);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 1000;
  backdrop-filter: blur(2px);
}

.modal-content {
  background-color: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: 12px;
  width: 560px;
  max-width: calc(100vw - 48px);
  max-height: calc(100vh - 64px);
  display: flex;
  flex-direction: column;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.25);
  overflow: hidden;
}

.modal-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-4) 20px var(--sp-3);
  border-bottom: 1px solid var(--border);

  h3 { font-size: 15px; font-weight: 600; color: var(--text-main); }
}

.close-btn {
  background: transparent;
  border: none;
  color: var(--text-muted);
  cursor: pointer;
  font-size: 13px;
  padding: 4px 8px;
  border-radius: var(--radius-sm);

  &:hover { background-color: var(--hover-bg); color: var(--text-main); }
}

.stats-loading, .stats-empty {
  padding: var(--sp-6) 20px;
  text-align: center;
  font-size: 13px;
  color: var(--text-muted);
}

.summary-cards {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 10px;
  padding: var(--sp-4) 20px;
}

.summary-card {
  padding: 14px 12px;
  border-radius: var(--radius-lg);
  background-color: var(--bg-base);
  border: 1px solid var(--border);
  text-align: center;

  &.accent {
    background-color: var(--accent);
    border-color: var(--accent);

    .summary-value, .summary-label { color: var(--accent-contrast); }
  }
}

.summary-value {
  font-size: 22px;
  font-weight: 700;
  color: var(--text-main);
  line-height: 1.2;
}

.summary-label {
  font-size: 11px;
  color: var(--text-muted);
  margin-top: 4px;
}

.rules-section {
  padding: 0 20px;
  overflow-y: auto;
  min-height: 0;
}

.rules-header {
  display: flex;
  justify-content: space-between;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.5px;
  color: var(--text-muted);
  padding-bottom: 6px;
  border-bottom: 1px solid var(--border);
}

.rules-list { padding: 4px 0 8px; }

.rule-row {
  display: grid;
  grid-template-columns: 20px 110px 1fr 48px 72px;
  gap: 8px;
  align-items: center;
  padding: 7px 4px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-main);
  transition: background-color var(--t-fast);

  &:hover { background-color: var(--hover-bg); }
}

.rule-rank { color: var(--text-muted); font-size: 11px; text-align: center; }
.rule-trigger { font-weight: 600; font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.rule-desc { color: var(--text-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.rule-count { text-align: right; font-weight: 600; color: var(--accent); }
.rule-chars { text-align: right; color: var(--text-muted); }

.stats-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 20px 16px;
  border-top: 1px solid var(--border);
  margin-top: 8px;
}

.stats-note { font-size: 11px; color: var(--text-muted); }

.reset-btn {
  padding: 6px 14px;
  font-size: 12px;
  border-radius: var(--radius-md);
  border: 1px solid #d13438;
  background: transparent;
  color: #d13438;
  cursor: pointer;

  &:hover:not(:disabled) { background-color: #d13438; color: #fff; }
  &:disabled { opacity: 0.4; cursor: not-allowed; }
}
</style>
