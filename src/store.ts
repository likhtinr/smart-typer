import { reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { TYPO_DICT } from './typoDict'
import { i18n } from './i18n'

// Локализованные литералы данных (описания/имена по умолчанию пишутся
// в правила пользователя один раз при создании и дальше редактируются).
const t = (key: string, params?: Record<string, unknown>) =>
  i18n.global.t(key, params ?? {}) as string

// Флаг однократного засева встроенного словаря опечаток:
// словарь редактируемый, поэтому после удаления всех пар повторно не засеваем.
const TYPO_SEED_KEY = 'typo-dict-seeded'

export interface ShortcutRule {
  id: string;
  trigger: string;
  description: string;
  contents: string[];
  screenshots?: string[];
  activation: string;
  delay: number;
  addSpace: boolean;
  matchCase: boolean;
  useEverywhere: boolean;
  isDeleted: boolean;
  /** Привязка к папке (PLAN.md 4.1); null/undefined — «Без папки». */
  folderId: string | null;
}

export function fitsImages(rules: ShortcutRule[], extra: string[]) {
  const size = (items: string[]) => items.reduce((n, item) => n + item.length, 0)
  return rules.reduce((n, rule) => n + size(rule.screenshots || []), size(extra)) <= 16 * 1024 * 1024
}

export interface Folder {
  id: string;
  name: string;
}

export interface UserVar {
  id: string;
  name: string;
  value: string;
  enabled: boolean;
}

// Состояние свёрнутости папок в сайдбаре — localStorage (PLAN.md 4.1)
const COLLAPSED_KEY = 'folders-collapsed'

function readCollapsed(): Set<string> {
  try {
    const raw = localStorage.getItem(COLLAPSED_KEY)
    return new Set(raw ? (JSON.parse(raw) as string[]) : [])
  } catch {
    return new Set()
  }
}

function writeCollapsed(collapsed: Set<string>) {
  localStorage.setItem(COLLAPSED_KEY, JSON.stringify([...collapsed]))
}

export const store = reactive({
  shortcuts: [] as ShortcutRule[],
  folders: [] as Folder[],
  collapsedFolders: readCollapsed(),
  userVars: [] as UserVar[],
  activeId: null as string | null,
  theme: (localStorage.getItem('app-theme') || 'system') as 'light' | 'dark' | 'system',
  isPaused: false, // Глобальный реактивный статус паузы
  showTrash: false,
  get activeShortcut() {
    return this.shortcuts.find((s: ShortcutRule) => s.id === this.activeId);
  },

  // --- ПАПКИ (PLAN.md 4.1) ---

  folderById(id: string | null | undefined): Folder | undefined {
    if (!id) return undefined;
    return this.folders.find((f: Folder) => f.id === id);
  },

  folderName(id: string | null | undefined): string {
    return this.folderById(id)?.name || '';
  },

  addFolder(name: string): string | null {
    const trimmed = name.trim();
    if (!trimmed || [...trimmed].length > 200) return null;
    // Дубликаты имён запрещены (регистронезависимо) — как в sync_folders Rust
    if (this.folders.some((f: Folder) => f.name.toLowerCase() === trimmed.toLowerCase())) {
      return null;
    }
    const id = crypto.randomUUID();
    this.folders.push({ id, name: trimmed });
    return id;
  },

  renameFolder(id: string, name: string): boolean {
    const trimmed = name.trim();
    if (!trimmed || [...trimmed].length > 200) return false;
    if (this.folders.some((f: Folder) =>
        f.id !== id && f.name.toLowerCase() === trimmed.toLowerCase())) {
      return false;
    }
    const folder = this.folders.find((f: Folder) => f.id === id);
    if (!folder) return false;
    folder.name = trimmed;
    return true;
  },

  /** Удаление папки: правила переезжают в «Без папки», не удаляются. */
  removeFolder(id: string) {
    this.folders = this.folders.filter((f: Folder) => f.id !== id);
    this.shortcuts.forEach((s: ShortcutRule) => {
      if (s.folderId === id) s.folderId = null;
    });
    this.collapsedFolders.delete(id);
    writeCollapsed(this.collapsedFolders);
  },

  moveRuleToFolder(ruleId: string, folderId: string | null) {
    const rule = this.shortcuts.find((s: ShortcutRule) => s.id === ruleId);
    if (rule) rule.folderId = folderId;
  },

  isCollapsed(id: string): boolean {
    return this.collapsedFolders.has(id);
  },

  toggleCollapsed(id: string) {
    if (this.collapsedFolders.has(id)) {
      this.collapsedFolders.delete(id);
    } else {
      this.collapsedFolders.add(id);
    }
    writeCollapsed(this.collapsedFolders);
  },

  /** Нормализация folderId: undefined → null (старые файлы без поля).
   * НЕ обнуляет «висячие» ссылки на отсутствующие папки — это было бы
   * разрушительно при повреждённом folders.json (review F9): такие правила
   * показывает «Без папки» (см. Sidebar), а ссылка сохраняется для восстановления.
   * Намеренное удаление папки обнуляет ссылки в removeFolder(). */
  migrateFolderIds() {
    this.shortcuts.forEach((s: ShortcutRule) => {
      if (s.folderId === undefined) s.folderId = null;
    });
  },

  /** Восстановление папок, утерянных из folders.json (битый файл/сбой IPC),
   * по «висячим» folderId в правилах: группировка возвращается, имена —
   * заглушки («Папка N») — пользователь переименует их сам. Вызывается только
   * при успешной загрузке И правил, И папок: иначе восстановление затрёт
   * настоящие папки на диске эхом неполных данных. */
  restoreOrphanFolders() {
    const known = new Set(this.folders.map((f: Folder) => f.id));
    const orphanIds = [...new Set(
      this.shortcuts
        .map((s: ShortcutRule) => s.folderId)
        .filter((id: string | null): id is string => !!id && !known.has(id))
    )];
    if (orphanIds.length === 0) return false;
    let n = this.folders.length + 1;
    for (const id of orphanIds) {
      // Гарантируем уникальность имени регистронезависимо — как валидирует
      // sync_folders на стороне Rust (иначе сохранение будет отклонено)
      const taken = (name: string) =>
        this.folders.some((f: Folder) => f.name.toLowerCase() === name.toLowerCase());
      let name = t('store.folderPlaceholder', { n });
      while (taken(name)) { n++; name = t('store.folderPlaceholder', { n }); }
      this.folders.push({ id, name });
      n++;
    }
    return true;
  },

  // Метод переключения паузы из любого компонента Vue
  async togglePause() {
    try {
      this.isPaused = await invoke<boolean>('toggle_pause');
    } catch (e) {
      console.error("Не удалось изменить статус паузы:", e);
    }
  },

  addShortcut() {
    const newId = crypto.randomUUID();
    this.shortcuts.push({
      id: newId,
      trigger: 'new',
      description: t('store.newRule'),
      contents: [t('store.newText')],
      activation: ';',
      delay: 250,
      addSpace: false,
      matchCase: false,
      useEverywhere: true,
      isDeleted: false,
      folderId: null
    });
    this.activeId = newId;
  },

  /** Дублирование активного правила: новый id, копия содержимого,
   * описание с суффиксом «(копия)», та же папка. Копия становится активной. */
  duplicateShortcut() {
    const src = this.activeShortcut;
    if (!src) return;
    if (!fitsImages(this.shortcuts, src.screenshots || [])) {
      window.alert(t('shots.total'))
      return
    }
    const copy: ShortcutRule = {
      ...JSON.parse(JSON.stringify(src)),
      id: crypto.randomUUID(),
      description: src.description
        ? `${src.description}${t('store.copySuffix')}`
        : t('store.copyOnly'),
      isDeleted: false,
    };
    this.shortcuts.push(copy);
    this.activeId = copy.id;
  },

  // --- СЛОВАРЬ ОПЕЧАТОК ---
  // Правила с activation === 'typo' больше не показываются в общем списке:
  // они живут в редактируемом словаре (TypoDictModal) и срабатывают
  // по границе слова на стороне Rust (matches_typo).

  get typoRules(): ShortcutRule[] {
    return this.shortcuts.filter((s: ShortcutRule) => s.activation === 'typo' && !s.isDeleted);
  },

  /** Миграция со старого представления: typo-правила в корзине больше нигде
   * не видны (корзина показывает только обычные правила), поэтому удаляем их —
   * пользователь уже отказался от этих пар. Одна мутация — одно автосохранение. */
  migrateTypoRules() {
    const trashedTypos = this.shortcuts.some(
      (s: ShortcutRule) => s.activation === 'typo' && s.isDeleted
    );
    if (trashedTypos) {
      this.shortcuts = this.shortcuts.filter(
        (s: ShortcutRule) => !(s.activation === 'typo' && s.isDeleted)
      );
    }
  },

  /** Однократный засев встроенного словаря при первом запуске новой версии.
   * Если typo-правила уже есть (активные или в корзине) — словарь уже
   * формировался пользователем, не засеваем и ничего не воскрешаем.
   * После удаления словаря пользователем повторный засев также не выполняется
   * (флаг в localStorage). */
  seedTypoDictIfNeeded() {
    if (localStorage.getItem(TYPO_SEED_KEY)) return;
    localStorage.setItem(TYPO_SEED_KEY, '1');
    // Словарь уже формировался пользователем (импорт/ручные правила) — не трогаем
    const hasTypos = this.shortcuts.some((s: ShortcutRule) => s.activation === 'typo');
    if (hasTypos) return;
    const newRules: ShortcutRule[] = TYPO_DICT.map(([typo, correct]) => this.makeTypoRule(typo, correct));
    // Одна мутация — одно автосохранение
    if (newRules.length > 0) {
      this.shortcuts = [...this.shortcuts, ...newRules];
    }
  },

  makeTypoRule(typo: string, correct: string): ShortcutRule {
    return {
      id: crypto.randomUUID(),
      trigger: typo,
      description: correct,
      contents: [correct],
      activation: 'typo',
      delay: 250,
      addSpace: false,
      matchCase: false,
      useEverywhere: true,
      isDeleted: false,
      folderId: null
    };
  },

  addTypoPair(typo: string, correct: string): ShortcutRule {
    const rule = this.makeTypoRule(typo, correct);
    this.shortcuts = [...this.shortcuts, rule];
    return rule;
  },

  removeTypoPair(id: string) {
    // Полное удаление мимо корзины: словарь — самостоятельная сущность
    this.shortcuts = this.shortcuts.filter((s: ShortcutRule) => s.id !== id);
  },

  /** Есть ли уже пара с такой опечаткой (без учёта регистра и пробелов)? */
  hasTypoPair(typo: string, exceptId?: string): boolean {
    const key = typo.trim().toLowerCase();
    return this.typoRules.some(
      (s: ShortcutRule) => s.trigger.trim().toLowerCase() === key && s.id !== exceptId
    );
  }
})