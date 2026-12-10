<template>
  <!-- Единый корень: иначе класс .editor из App.vue (flex: 1, overflow-y: auto)
       не наследуется — панель не скроллилась и низ формы (справка по переменным)
       обрезался на маленьких окнах -->
  <div class="editor-root">

  <div class="editor-container" v-if="store.activeShortcut">

    <!-- БАННЕР КОРЗИНЫ -->
    <div class="trash-banner" v-if="store.activeShortcut.isDeleted">
      <div class="trash-text">{{ t('editor.trashBanner') }}</div>
      <div class="trash-actions">
        <button class="restore-btn" @click="store.activeShortcut.isDeleted = false; store.showTrash = false;">{{ t('editor.restore') }}</button>
        <button class="hard-delete-btn" @click="hardDelete">{{ t('editor.deleteForever') }}</button>
      </div>
    </div>

    <!-- Форма редактирования показывается только для АКТИВНОГО правила -->
    <template v-if="!store.activeShortcut.isDeleted">

    <div class="section-title">{{ t('editor.title') }}</div>
    <div v-for="issue in issuesByRule.get(store.activeShortcut.id)" :key="issue.other.id" class="rule-note">
      {{ t('quality.' + issue.kind) }}
      <button v-if="issue.other.activation!=='typo'" @click="store.activeId=issue.other.id">
        {{ keyOf(issue.other) }} · {{ issue.other.description }}
      </button>
      <span v-else>{{ keyOf(issue.other) }} · {{ t('quality.typo') }}</span>
    </div>
    <p v-if="!usable(store.activeShortcut.trigger)" class="rule-note">{{ t('quality.trigger') }}</p>
    <p v-if="!store.activeShortcut.contents.some(usable)" class="rule-note">{{ t('quality.empty') }}</p>
    <p v-else-if="store.activeShortcut.contents.some((v: string) => !usable(v))" class="rule-note">{{ t('quality.skip') }}</p>
    <p v-if="store.activeShortcut.contents.some(incomplete)" class="rule-note">{{ t('quality.syntax') }}</p>

    <div class="form-row">
      <div class="form-group">
        <label>{{ t('editor.shortcutLabel') }}</label>
        <input type="text" v-model="store.activeShortcut.trigger" maxlength="100"/>
      </div>
      <div class="form-group">
        <label>{{ t('editor.descLabel') }}</label>
        <input type="text" v-model="store.activeShortcut.description" maxlength="200"/>
      </div>
    </div>

    <div class="form-group">
      <div class="textarea-header">
        <label>{{ t('editor.expandInto', { n: store.activeShortcut.contents.length }) }}</label>
        <div class="textarea-tools">
          <!-- Быстрая вставка популярных токенов в позицию курсора:
               не нужно искать их в справке и копировать -->
          <button
              v-for="tk in QUICK_TOKENS"
              :key="tk"
              class="token-insert-btn mono"
              :title="t('editor.insertToken', { token: tk })"
              @click="insertToken(tk)"
          >{{ tk }}</button>
          <button @click="store.activeShortcut.contents.push('')" :title="t('editor.addVariantTitle')"><b>{{ t('editor.addVariant') }}</b></button>
        </div>
      </div>

      <div
          v-for="(_, index) in (store.activeShortcut.contents || [])"
          :key="index"
          class="textarea-wrapper"
      >
        <textarea
            :ref="el => setTextareaRef(index, el as HTMLTextAreaElement | null)"
            v-model="store.activeShortcut.contents[index]"
            rows="5"
            :placeholder="t('editor.contentPlaceholder')"
            maxlength="5000"
            class="content-textarea"
            @focus="focusedTextarea = index"
        ></textarea>
        <!-- Счётчик символов: виден при фокусе поля (и остаётся после ухода
             фокуса до смены правила — полезно держать лимит в виду) или при
             приближении к лимиту -->
        <span
            class="char-counter mono"
            :class="{ near: (store.activeShortcut.contents[index] || '').length >= 4500 }"
            v-if="focusedTextarea === index || (store.activeShortcut.contents[index] || '').length >= 4500"
        >{{ (store.activeShortcut.contents[index] || '').length }}/5000</span>
        <button
            v-if="(store.activeShortcut.contents?.length || 0) > 1"
            @click="promptDeleteVariant(index)"
            class="delete-variant-btn"
            :title="t('editor.deleteVariantTitle')"
        >
          <!-- Аккуратный SVG-крестик -->
          <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
            <line x1="18" y1="6" x2="6" y2="18"></line>
            <line x1="6" y1="6" x2="18" y2="18"></line>
          </svg>
        </button>
    </div>
  </div>

    <Screenshots :key="store.activeShortcut.id" :rule="store.activeShortcut" />

    <!-- СПРАВКА ПО ПЕРЕМЕННЫМ ШАБЛОНА -->
    <div class="templates-help">
      <div class="templates-header" @click="showTemplatesHelp = !showTemplatesHelp">
        <span class="templates-toggle">{{ showTemplatesHelp ? '▾' : '▸' }}</span>
        {{ t('editor.tokensHeader') }}
        <span class="templates-sub">{{ t('editor.tokensSub') }}</span>
      </div>
      <Transition name="modal-fade">
        <div v-if="showTemplatesHelp" class="templates-body anim-slide-up">
          <div class="templates-copy-hint">{{ t('editor.copyHint') }}</div>
          <div v-for="item in TEMPLATE_HELP" :key="item.code" class="template-item">
            <span class="template-codes">
              <code
                  v-for="code in splitCodes(item.code)"
                  :key="code"
                  class="mono template-code"
                  :class="{ copied: copiedCode === code }"
                  :title="copiedCode === code ? t('editor.copied') : t('editor.clickToCopy')"
                  @click="copyToken(code)"
              >{{ copiedCode === code ? '✓' : code }}</code>
            </span>
            <span>{{ item.desc }}</span>
          </div>
        </div>
      </Transition>
    </div>

    <div class="settings-grid">
      <div class="checkbox-group">
        <label class="checkbox-label">
          <input type="checkbox" v-model="store.activeShortcut.addSpace" />
          <span>{{ t('editor.addSpace') }}</span>
        </label>
        <label class="checkbox-label">
          <input type="checkbox" v-model="store.activeShortcut.matchCase" />
          <span>{{ t('editor.matchCase') }}</span>
        </label>
        <label class="checkbox-label">
          <input type="checkbox" v-model="store.activeShortcut.useEverywhere" />
          <span>{{ t('editor.useEverywhere') }}</span>
        </label>
      </div>

      <div class="select-group">
        <div class="inline-form-group">
          <label>{{ t('editor.activationLabel') }}</label>
          <select v-model="store.activeShortcut.activation">
            <option value=";">{{ t('editor.actSemicolon') }}</option>
            <option value="!">{{ t('editor.actBang') }}</option>
            <option value="none">{{ t('editor.actNone') }}</option>
          </select>
        </div>
        <!-- Выбор папки — показывается, когда папки созданы (иначе смысла нет) -->
        <div class="inline-form-group" v-if="store.folders.length > 0">
          <label>{{ t('editor.folderLabel') }}</label>
          <select :value="editorFolderValue" @change="onFolderChange">
            <option value="">{{ t('sidebar.noFolder') }}</option>
            <option v-for="f in store.folders" :key="f.id" :value="f.id">{{ f.name }}</option>
          </select>
        </div>
        <div class="inline-form-group">
          <label>{{ t('editor.delayLabel') }}</label>
          <input type="number" :key="store.activeShortcut.id" :value="delayDraft" min="0" max="3600000" step="1"
            :aria-invalid="delayValue(delayDraft)===null" @input="editDelay" @blur="resetDelay" />
          <small v-if="delayValue(delayDraft)===null" role="alert">{{ t('disk.delay') }}</small>
        </div>
      </div>
    </div>

    <div class="test-section">
      <div class="section-title">{{ t('editor.testTitle') }}</div>
      <div class="test-row">
        <span>{{ t('editor.testPrompt') }}</span>
        <!-- Привязываем v-model, подсказку placeholder и нажатие Enter -->
        <input
            type="text"
            :placeholder="expectedTrigger"
            class="test-input"
            v-model="testInput"
            @keyup.enter="runTest"
            maxlength="100"
        />
        <span>{{ t('editor.testResult') }}</span>
        <button class="test-btn" @click="runTest">{{ t('editor.testBtn') }}</button>
      </div>
      <!-- Выводим результат -->
      <div class="test-output" :class="{ 'error': testIsError, 'success': testIsSuccess }">
        {{ testOutput }}
      </div>
    </div>

    </template>

  </div>

  <div v-else class="empty-state">
    {{ t('editor.emptyState') }}
  </div>

  </div>
</template>

<script setup lang="ts">
import { ref, computed, watch, nextTick } from 'vue'
import { useI18n } from 'vue-i18n'
import { store } from '../store'
import Screenshots from './Screenshots.vue'
import { builtinTokenHelp } from '../tokens'
import { toast } from '../toast'
import { usable, issuesByRule, keyOf, incomplete } from '../ruleChecks'
import { delayValue } from '../saveQueue'
const delayDraft=ref('')
function resetDelay(){delayDraft.value=String(store.activeShortcut?.delay??250)}
watch(()=>store.activeShortcut,resetDelay,{immediate:true,flush:'sync'})
function editDelay(event:Event){
  delayDraft.value=(event.target as HTMLInputElement).value
  const n=delayValue(delayDraft.value)
  if(n!==null&&store.activeShortcut)store.activeShortcut.delay=n
}

const { t } = useI18n()

// --- УДАЛЕНИЕ ВАРИАНТА ТЕКСТА ---
// Удаление обратимо — вместо модалки подтверждения сразу удаляем и
// предлагаем «Отменить» тостом (review, minor: единый UX со всеми
// обратимыми удалениями — правило, папка, пара словаря, переменная).
const promptDeleteVariant = (index: number) => {
  const rule = store.activeShortcut;
  if (!rule) return;
  const removed = rule.contents.splice(index, 1)[0];
  if (removed === undefined) return;
  // Превью удалённого текста в сообщении: пользователю видно, что откатывать,
  // и разные варианты не дают одинаковый текст тоста
  const oneLine = removed.replace(/\s*\n\s*/g, ' ').trim();
  const preview = oneLine.length > 40 ? oneLine.slice(0, 40) + '…' : oneLine;
  toast(t('toasts.variantDeleted', { preview: preview || '—' }), 'info', undefined, {
    actionLabel: t('common.undo'),
    onAction: () => {
      // Правило могли удалить/сменить за время показа тоста — проверяем
      if (store.shortcuts.includes(rule)) {
        rule.contents.splice(Math.min(index, rule.contents.length), 0, removed);
      }
    },
  });
}

const testInput = ref('')
const testOutput = ref('')
// Статус теста: класс результата не зависит от локали (❌/✅ остались в тексте,
// но поиск по строке ненадёжен после i18n — ведём явный статус)
const testStatus = ref<'idle' | 'success' | 'error'>('idle')
const testIsSuccess = computed(() => testStatus.value === 'success')
const testIsError = computed(() => testStatus.value === 'error')

// --- БЫСТРАЯ ВСТАВКА ТОКЕНОВ (IDEAS.md §3) ---
// Популярные токены — кнопками над полем текста; вставка в позицию курсора
// последней сфокусированной textarea (или в конец, если фокуса не было).
const QUICK_TOKENS = ['{{date}}', '{{time}}', '{{clipboard}}', '{{ask:}}', '{{cursor}}']
const focusedTextarea = ref<number | null>(null)
const textareaRefs = new Map<number, HTMLTextAreaElement>()

function setTextareaRef(index: number, el: HTMLTextAreaElement | null) {
  if (el) textareaRefs.set(index, el)
  else textareaRefs.delete(index)
}

function insertToken(token: string) {
  const rule = store.activeShortcut
  if (!rule) return
  // Целевое поле: последнее сфокусированное, иначе первое
  const index = focusedTextarea.value !== null && focusedTextarea.value < rule.contents.length
    ? focusedTextarea.value
    : 0
  const el = textareaRefs.get(index)
  const current = rule.contents[index] ?? ''

  let start = current.length
  let end = current.length
  if (el && typeof el.selectionStart === 'number') {
    start = el.selectionStart
    end = el.selectionEnd
  }
  // Не обходим maxlength=5000 (review F5): если токен не помещается —
  // вставку пропускаем, иначе счётчик «N/5000» стал бы недостоверным
  const next = current.slice(0, start) + token + current.slice(end)
  if (next.length > 5000) return
  rule.contents[index] = next

  // Возвращаем фокус и ставим курсор за вставленным токеном; для «{{ask:}}» —
  // внутрь (после «ask:»), чтобы пользователь сразу ввёл метку
  const caret = token === '{{ask:}}' ? start + 6 : start + token.length
  nextTick(() => {
    el?.focus()
    el?.setSelectionRange(caret, caret)
  })
}

function resetTest() {
  testInput.value = '';
  testOutput.value = t('editor.testPlaceholder');
  testStatus.value = 'idle';
}
resetTest();
// Подсказка-заглушка должна следовать за сменой языка
watch(() => t('editor.testPlaceholder'), (v) => {
  if (testStatus.value === 'idle') testOutput.value = v;
});

// Перенос правила в папку из редактора (select рядом с методом активации)
const onFolderChange = (e: Event) => {
  const rule = store.activeShortcut;
  if (!rule) return;
  const value = (e.target as HTMLSelectElement).value;
  rule.folderId = value === '' ? null : value;
}

// «Висячая» ссылка на удалённую папку показывается как «Без папки» —
// согласованно с сайдбаром (review F9-residual); при смене выбора
// нормализуется в null/валидный id
const editorFolderValue = computed(() => {
  const rule = store.activeShortcut;
  if (!rule || !rule.folderId) return '';
  return store.folderById(rule.folderId) ? rule.folderId : '';
});

// Автоматически вычисляем, как должно выглядеть сокращение с активатором
const expectedTrigger = computed(() => {
  const rule = store.activeShortcut;
  if (!rule) return '';
  if (rule.activation === ';') return ';' + rule.trigger;
  if (rule.activation === '!') return '!' + rule.trigger;
  return rule.trigger;
});

// Раскрытие шаблонов для предпросмотра (тест) — зеркалит логику Rust.
// Пользовательские переменные берутся из store (активные); counter/uuid/random
// показываются заглушками — предпросмотр не должен тратить номера счётчиков.
// Заглушки локализованы (editor.preview*); фактическую вставку делает Rust
// своими литералами — предпросмотр только иллюстрация.
const expandTemplatePreview = (text: string): string => {
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, '0');
  const date = `${pad(now.getDate())}.${pad(now.getMonth() + 1)}.${now.getFullYear()}`;
  const time = `${pad(now.getHours())}:${pad(now.getMinutes())}`;
  // День недели — по-русски: Rust подставляет русские названия независимо
  // от языка интерфейса (tokenHelp.weekday это оговаривает)
  const weekdays = ['воскресенье', 'понедельник', 'вторник', 'среда', 'четверг', 'пятница', 'суббота'];
  const weekday = weekdays[now.getDay()];
  const addDays = (days: number) => {
    const d = new Date(now.getTime() + days * 86400000);
    return `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`;
  };

  const activeVars = new Map(
    store.userVars
      .filter(v => v.enabled && v.name.trim())
      .map(v => [v.name.trim(), v.value])
  );

  // Вложенность 1: значение переменной раскрывается тем же обработчиком,
  // но без подстановки других переменных (как allow_vars=false в Rust)
  const replaceTokens = (src: string, allowVars: boolean): string =>
    src.replace(/\{\{([^}]+)\}\}/g, (full, token: string) => {
      const tk = token.trim();
      if (tk === 'date') return date;
      if (tk === 'time') return time;
      if (tk === 'datetime') return `${date} ${time}`;
      if (tk === 'weekday') return weekday;
      // Токены второй очереди (PLAN.md 4.2) — зеркалят Rust expand_half
      if (tk === 'year') return String(now.getFullYear());
      if (tk === 'month') return pad(now.getMonth() + 1);
      if (tk === 'day') return pad(now.getDate());
      if (tk === 'timestamp') return String(Math.floor(now.getTime() / 1000));
      if (tk === 'newline') return '⏎'; // визуализация перевода строки (как '|' у cursor)
      if (tk === 'user') return t('editor.previewUser');
      if (tk.startsWith('env:')) return `[env: ${tk.slice(4).trim()}]`;
      if (tk === 'clipboard') return t('editor.previewClipboard');
      if (tk === 'cursor') return '|'; // визуализация позиции курсора
      if (tk === 'counter' || tk.startsWith('counter:')) return t('editor.previewCounter');
      if (tk === 'uuid') return '[uuid]';
      if (tk.startsWith('random:')) {
        // Только десятичные цифры (как Rust parse::<usize>): Number('0x6')===6
        // дало бы ложное срабатывание
        const raw = tk.slice(7).trim();
        const n = /^\d+$/.test(raw) ? parseInt(raw, 10) : NaN;
        return Number.isInteger(n) && n >= 1 && n <= 64 ? '0'.repeat(n) : t('editor.previewInvalid', { token: tk });
      }
      // Зеркалит Rust expand_date_offset: внутренние пробелы допустимы
      // («{{date+ 7 d}}» работает), нецифровые числа («0x6») — нет
      const m = /^date([+-])\s*(\d+)\s*([dw])$/.exec(tk);
      if (m) {
        const days = parseInt(m[2], 10) * (m[3] === 'w' ? 7 : 1);
        return addDays(m[1] === '+' ? days : -days);
      }
      // Зеркалит Rust: невалидное смещение — та же заглушка
      if (tk.startsWith('date+') || tk.startsWith('date-')) return t('editor.previewInvalid', { token: tk });
      if (tk.startsWith('date:')) return t('editor.previewDate', { fmt: tk.slice(5).trim() });
      if (tk.startsWith('time:')) return t('editor.previewTime', { fmt: tk.slice(5).trim() });
      if (tk.startsWith('ask:')) return `[${tk.slice(4).trim()}: ___]`;
      if (allowVars && activeVars.has(tk)) return replaceTokens(activeVars.get(tk)!, false);
      return full; // неизвестный токен оставляем как есть
    });

  return replaceTokens(text, true);
};

// Функция проверки и симуляции вставки
const runTest = () => {
  const rule = store.activeShortcut;
  const variants = rule?.contents.filter(usable) ?? [];
  if (!rule || !variants.length) {
    testOutput.value = t('editor.testNoContents');
    testStatus.value = 'error';
    return;
  }

  if (issuesByRule.value.get(rule.id)?.some(i=>i.kind==='duplicate')) {
    testOutput.value = t('quality.duplicate')
    testStatus.value = 'error'
    return
  }
  const expected = expectedTrigger.value;
  const actual = testInput.value.trim();

  // Проверяем совпадение с учетом настройки регистра
  let isMatch = false;
  if (rule.matchCase) {
    isMatch = (expected === actual);
  } else {
    isMatch = [...expected].length === [...actual].length && expected.toLowerCase() === actual.toLowerCase();
  }

  if (isMatch) {
    // Выбираем случайную фразу, как это делает Rust
    const randomIndex = Math.floor(Math.random() * variants.length);
    let result = expandTemplatePreview(variants[randomIndex]);

    // Добавляем пробел, если стоит галочка (символ нижнего подчеркивания чисто для визуализации в тесте)
    if (rule.addSpace) {
      result += ' ';
    }

    testOutput.value = t('editor.testOk', { result });
    testStatus.value = 'success';
  } else {
    testOutput.value = t('editor.testFail', { expected });
    testStatus.value = 'error';
  }
}

// --- СПРАВКА ПО ШАБЛОНАМ ---
const showTemplatesHelp = ref(false);
// Единый список встроенных токенов (src/tokens.ts, описания локализованы) +
// пользовательские переменные из store (реактивно: новые появляются сразу)
const TEMPLATE_HELP = computed(() => [
  ...builtinTokenHelp(t),
  { code: '{{' + t('vars.namePlaceholder') + '}}', desc: t('tokenHelp.userVar') },
  ...store.userVars
    .filter((v: { enabled: boolean; name: string }) => v.enabled && v.name.trim())
    .map((v: { name: string; value: string }) => ({
      code: `{{${v.name.trim()}}}`,
      desc: v.value.trim().length > 80 ? v.value.trim().slice(0, 80) + '…' : v.value.trim(),
    })),
]);

// Строки вида «{{date+7d}} / {{date-2w}}» разбиваем на отдельные кликабельные токены
const splitCodes = (code: string): string[] =>
  code.split('/').map(s => s.trim()).filter(s => s.length > 0);

// Копирование токена по клику
const copiedCode = ref<string | null>(null);
let copiedTimer: ReturnType<typeof setTimeout> | null = null;

const copyToken = async (code: string) => {
  try {
    await navigator.clipboard.writeText(code);
  } catch {
    // Fallback для окружений без Clipboard API (WebView без фокуса и т.п.)
    const ta = document.createElement('textarea');
    ta.value = code;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    document.body.removeChild(ta);
  }
  copiedCode.value = code;
  if (copiedTimer) clearTimeout(copiedTimer);
  copiedTimer = setTimeout(() => { copiedCode.value = null }, 1200);
}

// Очищаем тестовые поля при переключении на другое правило в сайдбаре
watch(() => store.activeId, () => {
  resetTest();
  focusedTextarea.value = null;
  textareaRefs.clear();
});

// Полное удаление (из корзины) — необратимое действие, поэтому остаётся
// confirm(); обратимые удаления переведены на снакбар «Отменить» (toast action).
const hardDelete = () => {
  if (confirm(t('editor.confirmHardDelete'))) {
    const removed = store.shortcuts.filter(s => s.id === store.activeId);
    store.shortcuts = store.shortcuts.filter(s => s.id !== store.activeId);
    store.activeId = null;
    // Страховка: правило уже не вернуть из корзины, но тост хотя бы сообщит.
    // Отмена не предлагается — удаление подтверждено пользователем явно.
    if (removed.length > 0) toast(t('toasts.ruleDeleted'), 'info');
  }
}

</script>

<style scoped lang="scss">
.rule-note { margin: 6px 0; padding: 8px 12px; border-left: 3px solid #d99023; background: rgba(217,144,35,.12); line-height: 1.45; }
.rule-note button { color: inherit; text-decoration: underline; cursor: pointer; }
/* Корень компонента: наследует класс .editor из App.vue (flex: 1, padding),
   здесь добавляем только прокрутку по всей высоте панели */
.editor-root {
  height: 100%;
  overflow-y: auto;
  box-sizing: border-box;
}

.editor-container {
  display: flex;
  flex-direction: column;
  gap: 20px;
  box-sizing: border-box;
  width: 100%;
}

.empty-state {
  display: flex; align-items: center; justify-content: center;
  height: 100%; color: var(--text-muted); font-size: 14px;
  padding: 20px;
}.section-title { font-weight: 600; font-size: 14px; color: var(--text-main); margin-bottom: -10px; }

/* Справка по переменным шаблона */
.templates-help {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background-color: var(--bg-sidebar);
  overflow: hidden;
}
.templates-header {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 14px;
  font-size: 13px;
  font-weight: 500;
  color: var(--text-main);
  cursor: pointer;
  user-select: none;
  transition: background-color var(--t-fast);

  &:hover { background-color: var(--hover-bg); }
}
.templates-toggle { color: var(--text-muted); width: 12px; }
.templates-sub { margin-left: auto; font-size: 11px; font-weight: 400; color: var(--text-muted); }
.templates-body {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 14px 14px;
  border-top: 1px solid var(--border);
  /* Список токенов вырос (13+ пунктов) — ограничиваем высоту и скроллим,
     чтобы справка не вылезала за пределы окна редактора */
  max-height: 240px;
  overflow-y: auto;
}
.templates-copy-hint {
  font-size: 10px;
  color: var(--text-muted);
  text-transform: uppercase;
  letter-spacing: 0.5px;
  margin-bottom: 2px;
}
.template-item {
  display: flex;
  align-items: baseline;
  gap: 12px;
  font-size: 12px;
  color: var(--text-muted);
}
.template-codes {
  display: flex;
  flex-shrink: 0;
  flex-wrap: wrap;
  gap: 4px;
  min-width: 190px;
}
.template-code {
  padding: 2px 8px;
  font-size: 11px;
  border-radius: var(--radius-sm);
  background-color: var(--accent-soft);
  color: var(--accent);
  cursor: pointer;
  user-select: none;
  transition: background-color var(--t-fast), color var(--t-fast), transform var(--t-fast);

  &:hover { background-color: var(--accent); color: var(--accent-contrast); }
  &:active { transform: scale(0.96); }

  &.copied {
    background-color: #107c41;
    color: #fff;
    font-weight: 700;
  }
}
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

.textarea-header { display: flex; justify-content: space-between; align-items: flex-end; gap: var(--sp-2); }
.textarea-tools { display: flex; flex-wrap: wrap; gap: var(--sp-1); align-items: center; }
.textarea-tools button {
  background: var(--bg-sidebar); border: 1px solid var(--input-border);
  color: var(--text-main); border-radius: 4px; padding: 4px 10px; cursor: pointer;
  &:hover { background: var(--hover-bg); }
}

/* Кнопки быстрой вставки токенов — компактнее, моноширинные */
.token-insert-btn {
  padding: 3px 8px !important;
  font-size: 11px;
  color: var(--accent) !important;
  border-color: var(--accent-soft) !important;
  background: var(--accent-soft) !important;
  &:hover { background: var(--accent) !important; color: var(--accent-contrast) !important; }
}

.settings-grid {
  display: grid; grid-template-columns: 1fr 1fr; gap: 20px;
  background-color: var(--bg-sidebar); padding: var(--sp-4);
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

/* Счётчик символов: правый нижний угол поля. pointer-events: none —
   не мешает клику/выделению текста; фон — панель, чтобы читался поверх текста */
.char-counter {
  position: absolute;
  right: 10px;
  bottom: 8px;
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background-color: color-mix(in srgb, var(--bg-panel) 82%, transparent);
  color: var(--text-muted);
  font-size: 10px;
  pointer-events: none;
  user-select: none;

  &.near { color: #d13438; font-weight: 600; }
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
  padding: var(--sp-4); border-radius: 6px; display: flex; flex-direction: column; gap: 12px;
}
.trash-text { color: #d13438; font-weight: 500; font-size: 13px; }
.trash-actions { display: flex; gap: 10px; }
.trash-actions button { padding: 6px 16px; border-radius: 4px; font-size: 13px; cursor: pointer; border: none; font-weight: 500;}
.restore-btn { background-color: var(--accent); color: white; }
.hard-delete-btn { background-color: transparent; color: #d13438; border: 1px solid #d13438; }
.hard-delete-btn:hover { background-color: #d13438; color: white; }
</style>