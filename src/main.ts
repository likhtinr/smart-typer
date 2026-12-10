import { createApp } from "vue";
import "./styles.css";

import "@fontsource/inter/latin-400.css";
import "@fontsource/inter/latin-500.css";
import "@fontsource/inter/latin-600.css";
import "@fontsource/inter/latin-700.css";
import "@fontsource/inter/cyrillic-400.css";
import "@fontsource/inter/cyrillic-500.css";
import "@fontsource/inter/cyrillic-600.css";
import "@fontsource/inter/cyrillic-700.css";
import "@fontsource/jetbrains-mono/cyrillic-400.css";
import "@fontsource/jetbrains-mono/cyrillic-500.css";

// Альтернативные гарнитуры интерфейса (PLAN.md 4.3): вариативные шрифты,
// один файл на подмножество (cyrillic/latin/cyrillic-ext), веса 200–1000.
// Подгружаются только реально используемые подмножества (unicode-range).
import "@fontsource-variable/mulish/wght.css";
import "@fontsource-variable/manrope/wght.css";
import "@fontsource-variable/golos-text/wght.css";
import "@fontsource-variable/onest/wght.css";

import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { applyAccent, getStoredAccent } from "./accent";
import { applyFont, getStoredFont } from "./font";
import { isDarkResolved, isGlassEnabled, syncGlassWithBackend, watchGlassStatus } from "./glass";
import { i18n, applyStoredLocale, applyLocaleAttr } from "./i18n";

// Роутинг по окнам: main / picker / ask
async function bootstrap() {
  const label = getCurrentWindow().label;
  const root = document.documentElement;
  root.classList.add(`window-${label}`);

  // Акцент, шрифт, тема и язык — общие для всех окон (main/picker/ask)
  applyAccent(getStoredAccent());
  applyFont(getStoredFont());
  root.setAttribute("data-theme", isDarkResolved() ? "dark" : "light");
  applyStoredLocale();
  applyLocaleAttr();

  // Синхронизируем сохранённые настройки стекла/темы с Rust.
  // Только из окна main: состояние общее (managed state), а событие
  // glass-status рассылается всем окнам — picker/ask получают статус
  // через watchGlassStatus без дублирующих команд (review F4).
  if (label === "main") {
    syncGlassWithBackend(isGlassEnabled()).catch(() => {});
  }
  watchGlassStatus().catch(() => {});

  // Главное окно уведомляет о смене темы/акцента/шрифта/языка — обновляем и здесь
  listen("appearance-changed", () => {
    applyAccent(getStoredAccent());
    applyFont(getStoredFont());
    root.setAttribute("data-theme", isDarkResolved() ? "dark" : "light");
    applyStoredLocale();
    applyLocaleAttr();
  }).catch(() => {});

  let AppComponent;
  if (label === "picker") {
    AppComponent = (await import("./components/Picker.vue")).default;
  } else if (label === "ask") {
    AppComponent = (await import("./components/Ask.vue")).default;
  } else {
    AppComponent = (await import("./App.vue")).default;
  }

  createApp(AppComponent).use(i18n).mount("#app");
}

bootstrap();
