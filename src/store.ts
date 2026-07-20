import { reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'

export interface ShortcutRule {
  id: string;
  trigger: string;
  description: string;
  contents: string[];
  activation: string;
  delay: number;
  addSpace: boolean;
  matchCase: boolean;
  useEverywhere: boolean;
  isDeleted: boolean;
}

export const store = reactive({
  shortcuts: [] as ShortcutRule[],
  activeId: null as string | null,
  theme: (localStorage.getItem('app-theme') || 'system') as 'light' | 'dark' | 'system',
  isPaused: false, // Глобальный реактивный статус паузы
  showTrash: false,

  async init() {
    try {
      const loadedShortcuts = await invoke<ShortcutRule[]>('load_shortcuts');
      this.shortcuts = loadedShortcuts;
      if (this.shortcuts.length > 0) {
        this.activeId = this.shortcuts[0].id;
      }

      // Запрашиваем у Rust текущий статус паузы при старте
      this.isPaused = await invoke<boolean>('get_pause_status');
    } catch (e) {
      console.error("Ошибка загрузки сокращений:", e);
    }
  },

  get activeShortcut() {
    return this.shortcuts.find((s: ShortcutRule) => s.id === this.activeId);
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
    const newId = Date.now().toString();
    this.shortcuts.push({
      id: newId,
      trigger: 'new',
      description: 'Новое правило',
      contents: ['Текст...'],
      activation: ';',
      delay: 250,
      addSpace: false,
      matchCase: false,
      useEverywhere: true,
      isDeleted: false
    });
    this.activeId = newId;
  },

  removeShortcut() {
    this.shortcuts = this.shortcuts.filter(s => s.id !== this.activeId);
    if (this.shortcuts.length > 0) {
      this.activeId = this.shortcuts[0].id;
    } else {
      this.activeId = '';
    }
  }
})