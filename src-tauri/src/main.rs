#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod storage;
mod images;
mod updates;
mod privacy;
mod rules;
mod preview;
use rules::{choose_variant, find_match, usable};
mod guard;
mod persistence;
#[cfg(windows)] mod delivery;
#[cfg(not(windows))] mod legacy_input;
use chrono::{Datelike, Duration as ChronoDuration, Local};

use rand::seq::IteratorRandom;
use rand::RngExt;
use rdev::{listen, Event, EventType, Key as RdevKey};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow, WindowEvent,
};

#[cfg(windows)] use delivery::{Target,capture};
#[cfg(not(windows))] type Target=();
#[cfg(not(windows))] fn capture()->Option<Target>{Some(())}


// Должен быть больше максимальной длины триггера (в UI — 100 символов)
const BUFFER_LIMIT_CHARS: usize = 128;
/// Идентификатор иконки трея (TrayIconBuilder::with_id / tray_by_id)
const TRAY_ID: &str = "main_tray";

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(1);

fn default_delay() -> u64 { 250 }
fn default_true() -> bool { true }

#[derive(Debug, Deserialize, Serialize, Clone)]
struct ShortcutRule {
    id: String,
    trigger: String,
    description: String,
    contents: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "images::read")]
    screenshots: Vec<images::Screenshot>,
    activation: String,
    #[serde(default = "default_delay")]
    delay: u64,
    #[serde(rename = "addSpace", default)]
    add_space: bool,
    #[serde(rename = "matchCase", default)]
    match_case: bool,
    #[serde(rename = "useEverywhere", default = "default_true")]
    use_everywhere: bool,
    #[serde(rename = "isDeleted", default)]
    is_deleted: bool,
    /// Привязка к папке (PLAN.md 4.1). None — «Без папки».
    /// `#[serde(default)]` — старые shortcuts.json без поля читаются как раньше.
    #[serde(rename = "folderId", default)]
    folder_id: Option<String>,
}

// --- ПАПКИ И ПОЛЬЗОВАТЕЛЬСКИЕ ПЕРЕМЕННЫЕ ---

/// Папка группировки правил. Порядок = порядок элементов в массиве.
#[derive(Debug, Deserialize, Serialize, Clone)]
struct Folder {
    id: String,
    name: String,
}

/// Пользовательская переменная шаблона: `{{имя}}` -> `value`.
/// Значение может содержать встроенные токены (раскрываются с глубиной 1);
/// ссылки на другие переменные НЕ раскрываются (защита от циклов).
#[derive(Debug, Deserialize, Serialize, Clone)]
struct UserVar {
    #[serde(default)]
    id: String,
    name: String,
    value: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

// --- СТАТИСТИКА ИСПОЛЬЗОВАНИЯ ---

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
struct RuleStat {
    trigger: String,
    description: String,
    count: u64,
    chars: u64,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
struct UsageStats {
    per_rule: HashMap<String, RuleStat>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct RuleStatOut {
    id: String,
    trigger: String,
    description: String,
    count: u64,
    chars: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatsPayload {
    total_count: u64,
    total_chars: u64,
    total_seconds: u64,
    rules: Vec<RuleStatOut>,
}

// --- PICKER ---

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PickerRule {
    id: String,
    trigger: String,
    activation: String,
    description: String,
    has_ask: bool,
    variants: usize,
    /// Имя папки для бейджа в панели фраз (PLAN.md 4.1); None — без папки.
    folder_name: Option<String>,
}

#[derive(Clone,Copy)]
struct Destination {
    // Explicit menu selections never target the last external window, even after an ask form.
    copy_only: bool,
    target: Option<Target>,
    generation: u64,
}
impl Destination {
    fn current(&self, d: &AppStateData, automatic: bool) -> bool {
        self.allowed(d.generation, d.is_paused, automatic)
    }
    fn allowed(&self, generation: u64, paused: bool, automatic: bool) -> bool {
        self.generation == generation && (!automatic || !paused)
    }
    fn matches(&self) -> bool {
        !self.copy_only && self.target.is_some() && self.target == capture()
    }
}
struct PendingAsk {
    rule: ShortcutRule,
    trigger_len: usize,
    dest: Destination,
}

struct AppStateData {
    privacy: privacy::Settings,
    input:guard::Input,
    rules: Vec<ShortcutRule>,
    /// Папки правил (PLAN.md 4.1). Порядок массива = порядок в сайдбаре.
    folders: Vec<Folder>,
    buffer: String,
    is_paused: bool,
    focused_windows: HashSet<String>,
    pending_foreground: Option<Destination>,
    generation:u64,
    typing_target:Option<Target>,
    preview_ticket: Option<preview::Ticket>,
    pending_asks: HashMap<u64, PendingAsk>,
    stats: UsageStats,
    /// Полный список пользовательских переменных (включая отключённые) —
    /// для load_vars/менеджера; подстановка использует `vars`.
    raw_vars: Vec<UserVar>,
    /// Активные пользовательские переменные {{имя}} -> значение (PLAN.md 4.2).
    /// Хранится в раскрытом виде: отключённые/пустые имена сюда не попадают.
    vars: HashMap<String, String>,
    /// Счётчики {{counter:Имя}} — инкрементируются при раскрытии.
    counters: HashMap<String, u64>,
    glass_ok: bool,
    glass_enabled: bool,
    /// Текущая горячая клавиша панели фраз (для корректной перерегистрации:
    /// сначала регистрируем новую, затем снимаем старую — set_picker_shortcut).
    picker_shortcut: String,
    /// Горячая клавиша паузы (PLAN.md 2.2); None — не назначена.
    pause_shortcut: Option<String>,
    /// Распарсенное сочетание паузы — для сравнения в обработчике
    /// глобальных клавиш (строковый Display ненадёжен для сравнения).
    pause_shortcut_parsed: Option<Shortcut>,
    /// Пункт трей-меню «Приостановить»: текст синхронизируется при любом
    /// переключении паузы (трей/команда/глобальный хоткей — toggle_pause_internal).
    pause_menu_item: Option<MenuItem<tauri::Wry>>,
    /// Иконка трея для состояния паузы (производная от стандартной:
    /// затемнение + красная черта). None, если стандартная иконка недоступна.
    paused_tray_icon: Option<tauri::image::Image<'static>>,
    /// Тема приложения: Some(true) — тёмная, Some(false) — светлая,
    /// None — «системная» (webview и Mica следуют теме ОС; set_theme(None),
    /// чтобы не сломать prefers-color-scheme — review F1).
    theme_dark: Option<bool>,
    /// Зажатые модификаторы (Ctrl/Alt/Meta/AltGr) с моментом нажатия: пока хоть
    /// один держится, символы в буфер не пишутся — Ctrl+C не должен попадать
    /// туда как «c». Мгновенное нажатие автоматически снимает «залипание»,
    /// если событие KeyRelease было потеряно (переключение фокуса, пропуск rdev).
    modifiers: HashMap<RdevKey, Instant>,
    /// Момент последнего символа; буфер сбрасывается после паузы ввода.
    last_input: Option<Instant>,
}

type AppState = Arc<Mutex<AppStateData>>;

// --- ФАЙЛЫ ДАННЫХ ---

fn vars_map(list: &[UserVar]) -> HashMap<String, String> {
    list.iter()
        .filter(|v| v.enabled && !v.name.trim().is_empty())
        .map(|v| (v.name.trim().to_string(), v.value.clone()))
        .collect()
}

/// Имя, совпадающее со встроенным токеном: переменная с таким именем
/// никогда не сработает (в expand_half встроенный токен матчится раньше),
/// поэтому запрещаем его в sync_vars — зеркалит isBadName в VariablesModal.
fn is_builtin_token_name(name: &str) -> bool {
    const BUILTIN: [&str; 14] = [
        "date", "time", "datetime", "weekday", "clipboard", "cursor", "counter", "uuid",
        "year", "month", "day", "timestamp", "newline", "user",
    ];
    const PREFIXES: [&str; 8] = [
        "date:", "time:", "date+", "date-", "counter:", "random:", "ask:", "env:",
    ];
    let t = name.trim().to_lowercase();
    BUILTIN.contains(&t.as_str()) || PREFIXES.iter().any(|p| t.starts_with(p))
}

// --- ФОКУС ОКОН (для возврата фокуса после picker/ask) ---

fn show_window_label(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn hide_window_label(app: &AppHandle, label: &str, state: &AppState) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.hide();
    }
    // Скрытое окно не всегда генерирует Focused(false) — снимаем флаг вручную,
    // иначе глобальный слушатель залипнет (см. PLAN.md 1.1.C).
    if let Ok(mut data) = state.lock() {
        data.focused_windows.remove(label);
    }
}

/// Однократная подсказка при первом закрытии окна в трей (IDEAS.md §3
/// «Первый запуск и доверие»): пользователь не должен думать, что программа
/// «исчезла/вылетела». Системное уведомление (не in-app тост) — окно уже
/// скрыто, тост никто не увидит. Флаг — файл `.tray-hint-shown` в папке
/// данных: переживает переустановку данных, но сбрасывается вместе с ними.
/// Все шаги graceful: сбой любого — просто молча пропускаем подсказку
/// (PLAN.md 1.2.A: никаких expect в не-критичном пути).
fn show_tray_hint_once(app: &AppHandle) {
    use tauri_plugin_notification::NotificationExt;

    let Ok(dir) = app.path().app_data_dir() else { return };
    let flag = dir.join(".tray-hint-shown");
    if flag.exists() {
        return;
    }

    let _ = app
        .notification()
        .builder()
        .title("Шустропись")
        .body("Программа свёрнута в системный трей и продолжает работать. Клик по иконке трея вернёт окно; «Выход» в меню трея закроет её совсем.")
        .show();

    // Флаг пишем даже при Err(notify): повторять «неудавшуюся» подсказку
    // при каждом закрытии окна — хуже, чем не показать её ни разу.
    // create_dir_all — на случай свежего профиля: без каталога fs::write
    // тихо не сработает и подсказка повторится (review nit).
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(&flag, b"1");
}

// --- ШАБЛОНЫ {{...}} ---

/// Безопасное форматирование даты/времени: chrono `Display` возвращает Err
/// на невалидном strftime-формате (например `%Q`), а `to_string()` в таком
/// случае паникует. Формат задаёт пользователь, поэтому паника недопустима.
fn format_datetime(fmt: &str) -> String {
    use std::fmt::Write as _;
    let mut buf = String::new();
    match write!(buf, "{}", Local::now().format(fmt)) {
        Ok(()) => buf,
        Err(_) => format!("[неверный формат: {}]", fmt),
    }
}

/// Контекст раскрытия шаблона: значения {{ask:...}}, буфер обмена,
/// пользовательские переменные (PLAN.md 4.2) и счётчики {{counter}}.
///
/// Счётчики при реальной вставке бронируются ЗАРАНЕЕ и атомарно
/// (инкремент состояния под одним lock до раскрытия — review F2):
/// параллельные вставки не могут получить одинаковый номер.
struct ExpandCtx {
    values: HashMap<String, String>,
    clip: String,
    used_clip: bool,
    /// Активные пользовательские переменные: имя -> значение.
    vars: HashMap<String, String>,
    /// Забронированные номера счётчиков: имя -> очередь номеров
    /// (по числу вхождений токена, порядок = порядок появления).
    reserved: HashMap<String, VecDeque<u64>>,
    /// Текущие значения счётчиков — используются только в предпросмотре.
    counters: HashMap<String, u64>,
    /// Режим предпросмотра: счётчики показываются следующим номером и НЕ
    /// тратятся (иначе «Предпросмотр» в менеджере переменных расходовал бы
    /// номера счетов/обращений).
    preview: bool,
    slots: Option<preview::Slots>,
    offsets: HashMap<String, u64>,
}

impl ExpandCtx {
    /// Реальная вставка: номера счётчиков уже забронированы в состоянии.
    fn new(
        values: HashMap<String, String>,
        clip: String,
        vars: HashMap<String, String>,
        reserved: HashMap<String, VecDeque<u64>>,
    ) -> Self {
        Self {
            values,
            clip,
            used_clip: false,
            vars,
            reserved,
            counters: HashMap::new(),
            preview: false,
            slots: None,
            offsets: HashMap::new(),
        }
    }

    /// Предпросмотр: счётчики не тратятся.
    fn preview(
        values: HashMap<String, String>,
        clip: String,
        vars: HashMap<String, String>,
        counters: HashMap<String, u64>,
    ) -> Self {
        Self {
            values,
            clip,
            used_clip: false,
            vars,
            reserved: HashMap::new(),
            counters,
            preview: true,
            slots: None,
            offsets: HashMap::new(),
        }
    }
}

/// День недели по-русски (хроно-локали не подключаем ради одного токена).
fn weekday_ru(w: chrono::Weekday) -> &'static str {
    use chrono::Weekday::*;
    match w {
        Mon => "понедельник",
        Tue => "вторник",
        Wed => "среда",
        Thu => "четверг",
        Fri => "пятница",
        Sat => "суббота",
        Sun => "воскресенье",
    }
}

/// Первая непустая переменная окружения из списка ({{user}}: Windows —
/// USERNAME, macOS/Linux — USER). Нет ни одной — пустая строка, не паника.
fn env_var_first(names: &[&str]) -> String {
    for n in names {
        if let Ok(v) = std::env::var(n) {
            let v = v.trim();
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    String::new()
}

/// Дата со смещением для токенов {{date+7d}}/{{date-2w}}: spec = "+7d", "-2w".
/// d — дни, w — недели. None на любом невалидном входе (вызывающий подставит
/// заглушку вместо паники — как format_datetime).
fn expand_date_offset(spec: &str) -> Option<String> {
    let mut chars = spec.chars();
    let sign: i64 = match chars.next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let rest: String = chars.collect();
    // Границу последнего символа берём через char_indices — split_at по байтам
    // паниковал бы на многобайтовой единице (например «{{date+7д}}»)
    let last_idx = rest.char_indices().next_back()?.0;
    let (num, unit) = rest.split_at(last_idx);
    let n: i64 = num.trim().parse().ok()?;
    if n < 0 { return None; }
    let days = match unit {
        "d" => n,
        "w" => n.checked_mul(7)?,
        _ => return None,
    };
    let delta = ChronoDuration::try_days(sign.checked_mul(days)?)?;
    Local::now()
        .checked_add_signed(delta)
        .map(|dt| dt.format("%d.%m.%Y").to_string())
}

/// N случайных цифр (ведущие нули допустимы — коды подтверждения).
fn random_digits(n: usize) -> String {
    let mut rng = rand::rng();
    (0..n).map(|_| char::from(b'0' + rng.random_range(0..10u8))).collect()
}

/// UUID v4 из случайных байт (без новой зависимости — rand уже используется).
fn random_uuid_v4() -> String {
    let mut rng = rand::rng();
    let mut b = [0u8; 16];
    for x in b.iter_mut() {
        *x = rng.random::<u8>();
    }
    b[6] = (b[6] & 0x0f) | 0x40; // version 4
    b[8] = (b[8] & 0x3f) | 0x80; // variant RFC 4122
    let hex: String = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// Инкремент счётчика: первый вызов даёт 1. Пустое имя — счётчик по умолчанию.
/// В реальном режиме номер берётся из заранее забронированной очереди
/// (reserve_counters); в предпросмотре — «следующий» номер без траты.
fn next_counter(ctx: &mut ExpandCtx, name: &str) -> String {
    if let Some(slots) = ctx.slots.as_mut() {
        return slots.push(name);
    }
    if ctx.preview {
        let offset = ctx.offsets.entry(name.into()).or_default();
        *offset = offset.saturating_add(1);
        return ctx
            .counters
            .get(name)
            .copied()
            .unwrap_or(0)
            .checked_add(*offset)
            .map(|n| n.to_string())
            .unwrap_or_else(|| "[переполнение счётчика]".into());
    }
    match ctx.reserved.get_mut(name).and_then(|q| q.pop_front()) {
        Some(n) => n.to_string(),
        // Бронь не покрыла токен (не должно случаться: collect_counter_names
        // обходит тот же текст с той же семантикой) — выводим токен как есть,
        // номер не выдумываем
        None => {
            if name.is_empty() {
                "{{counter}}".to_string()
            } else {
                format!("{{{{counter:{}}}}}", name)
            }
        }
    }
}

/// Собирает имена счётчиков шаблона в порядке раскрытия: обходит текст и
/// значения пользовательских переменных (глубина 1 — как expand_half).
fn collect_counter_names(text: &str, vars: &HashMap<String, String>, allow_vars: bool, out: &mut Vec<String>) {
    let mut rest = text;
    while let Some(s) = rest.find("{{") {
        let after = &rest[s + 2..];
        match after.find("}}") {
            Some(e) => {
                let token = after[..e].trim();
                if token == "counter" {
                    out.push(String::new());
                } else if let Some(name) = token.strip_prefix("counter:") {
                    out.push(name.trim().to_string());
                } else if allow_vars {
                    if let Some(v) = vars.get(token) {
                        collect_counter_names(v, vars, false, out);
                    }
                }
                rest = &after[e + 2..];
            }
            None => break,
        }
    }
}

/// Бронирует номера счётчиков для шаблона: counters инкрементируются
/// на каждое вхождение токена, возвращает очереди номеров по именам.
/// Вызывается под одним lock состояния — параллельные вставки не могут
/// получить одинаковый номер (review F2).
fn reserve_counters(
    text: &str,
    vars: &HashMap<String, String>,
    counters: &mut HashMap<String, u64>,
) -> HashMap<String, VecDeque<u64>> {
    let mut names = Vec::new();
    collect_counter_names(text, vars, true, &mut names);
    let mut reserved: HashMap<String, VecDeque<u64>> = HashMap::new();
    for name in names {
        let next = {
            let entry = counters.entry(name.clone()).or_insert(0);
            *entry += 1;
            *entry
        };
        reserved.entry(name).or_default().push_back(next);
    }
    reserved
}

/// `allow_vars` — разрешение подставлять пользовательские переменные.
/// При раскрытии значения переменной передаётся false: глубина подстановки
/// ограничена 1, переменная не может ссылаться на другую (защита от циклов).
fn expand_half(text: &str, ctx: &mut ExpandCtx, allow_vars: bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(s) = rest.find("{{") {
        let after = &rest[s + 2..];
        match after.find("}}") {
            Some(e) => {
                let token = &after[..e];
                // Единый trim для всех токенов (review F3): «{{ date }}» и
                // «{{ подпись }}» работают одинаково; зеркало в TS-предпросмотре
                // (expandTemplatePreview) тримит так же.
                let t = token.trim();
                out.push_str(&rest[..s]);
                let piece = match t {
                    "date" => format_datetime("%d.%m.%Y"),
                    "time" => format_datetime("%H:%M"),
                    "datetime" => format_datetime("%d.%m.%Y %H:%M"),
                    "weekday" => weekday_ru(Local::now().weekday()).to_string(),
                    // Вторая очередь токенов (PLAN.md 4.2)
                    "year" => format_datetime("%Y"),
                    "month" => format_datetime("%m"),
                    "day" => format_datetime("%d"),
                    "timestamp" => Local::now().timestamp().to_string(),
                    "newline" => "\n".to_string(),
                    "user" => env_var_first(&["USERNAME", "USER"]),
                    "cursor" => String::new(),
                    "clipboard" => {ctx.used_clip=true;ctx.clip.clone()},
                    "counter" => next_counter(ctx, ""),
                    "uuid" => random_uuid_v4(),
                    t if t.starts_with("date:") => format_datetime(t[5..].trim()),
                    t if t.starts_with("time:") => format_datetime(t[5..].trim()),
                    t if t.starts_with("env:") => std::env::var(t[4..].trim()).unwrap_or_default(),
                    t if t.starts_with("date+") || t.starts_with("date-") => {
                        expand_date_offset(&t[4..])
                            .unwrap_or_else(|| format!("[неверный формат: {}]", t))
                    }
                    t if t.starts_with("counter:") => next_counter(ctx, t[8..].trim()),
                    t if t.starts_with("random:") => match t[7..].trim().parse::<usize>() {
                        Ok(n) if (1..=64).contains(&n) => random_digits(n),
                        _ => format!("[неверный формат: {}]", t),
                    },
                    t if t.starts_with("ask:") => ctx.values.get(t[4..].trim()).cloned().unwrap_or_default(),
                    // Пользовательская переменная: cloned() сразу снимает заем ctx.vars,
                    // чтобы рекурсивный вызов мог взять &mut ctx
                    t if allow_vars => match ctx.vars.get(t).cloned() {
                        Some(v) => expand_half(&v, ctx, false),
                        None => format!("{{{{{}}}}}", token),
                    },
                    // Неизвестный токен оставляем как есть — вдруг это буквальный текст
                    _ => format!("{{{{{}}}}}", token),
                };
                out.push_str(&piece);
                rest = &after[e + 2..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Раскрывает шаблон. Возвращает (текст, число символов слева от позиции {{cursor}}).
/// Вторая величина — Some(n), если маркер {{cursor}} присутствовал (нужно нажать Left n раз).
fn expand_template(text: &str, ctx: &mut ExpandCtx) -> (String, Option<usize>) {
    ctx.offsets.clear();
    const CURSOR: &str = "{{cursor}}";
    if let Some(pos) = text.find(CURSOR) {
        let left = expand_half(&text[..pos], ctx, true);
        let right = expand_half(&text[pos + CURSOR.len()..], ctx, true);
        let n = right.chars().count();
        (format!("{}{}", left, right), Some(n))
    } else {
        (expand_half(text, ctx, true), None)
    }
}

fn extract_ask_labels(text: &str) -> Vec<String> {
    let mut labels = Vec::new();
    let mut rest = text;
    // Сканируем все токены {{...}} и берём ask-метки по тримнутому имени —
    // та же семантика, что в expand_half (review F3: «{{ ask:Имя }}» с
    // пробелами должно открывать окно ask, а не раскрываться в пустоту)
    while let Some(s) = rest.find("{{") {
        let after = &rest[s + 2..];
        match after.find("}}") {
            Some(e) => {
                let token = after[..e].trim();
                if let Some(label) = token.strip_prefix("ask:") {
                    let label = label.trim();
                    if !label.is_empty() && !labels.contains(&label.to_string()) {
                        labels.push(label.to_string());
                    }
                }
                rest = &after[e + 2..];
            }
            None => break,
        }
    }
    labels
}

/// Ссылается ли текст на пользовательскую переменную с именем `name`
/// (токен {{name}}; пробелы по краям допускаются — expand_half тримит).
fn references_var(text: &str, name: &str) -> bool {
    let mut rest = text;
    while let Some(s) = rest.find("{{") {
        let after = &rest[s + 2..];
        match after.find("}}") {
            Some(e) => {
                if after[..e].trim() == name {
                    return true;
                }
                rest = &after[e + 2..];
            }
            None => break,
        }
    }
    false
}

/// Все ask-метки правила с учётом значений пользовательских переменных,
/// на которые оно реально ссылается (review F6: бейдж «форма» в picker
/// должен появляться, даже если {{ask:…}} спрятан внутри переменной).
/// Общая логика для request_expansion и get_picker_rules.
fn collect_ask_labels(rule: &ShortcutRule, vars: &HashMap<String, String>) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    let mut push_unique = |src: &str| {
        for l in extract_ask_labels(src) {
            if !labels.contains(&l) { labels.push(l); }
        }
    };
    for c in &rule.contents {
        push_unique(c);
        // Значения переменных, на которые ссылается этот вариант текста
        for (name, value) in vars {
            if references_var(c, name) {
                push_unique(value);
            }
        }
    }
    labels
}

// --- ВСТАВКА ТЕКСТА ---

static INSERT_LOCK: Mutex<()> = Mutex::new(());

#[tauri::command]
fn clipboard_pending(window: tauri::WebviewWindow) -> Result<usize, String> {
    if window.label() != "main" {
        return Err("Недоступно".into());
    }
    #[cfg(windows)]
    return Ok(delivery::backup_count());
    #[cfg(not(windows))]
    Ok(0)
}
#[tauri::command]
async fn resolve_clipboard(window: tauri::WebviewWindow, discard: bool) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Недоступно".into());
    }
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || delivery::resolve(discard))
        .await
        .map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    {
        let _ = discard;
        Ok(())
    }
}
#[cfg(windows)]
fn manual(app: &AppHandle, reason: String, text: &str) {
    use tauri_plugin_notification::NotificationExt;
    if delivery::has_backup() {
        let _ = app.emit_to("main", "clipboard-recovery", delivery::backup_count());
    }
    let _ = app.emit_to(
        "main",
        "manual-insertion",
        serde_json::json!({"reason":reason,"text":text}),
    );
    let _ = app
        .notification()
        .builder()
        .title("Шустропись")
        .body("Проверьте вставку. Подробности в главном окне.")
        .show();
}
#[cfg(windows)]
fn execute_replacement(
    app: &AppHandle,
    state: &AppState,
    rule: &ShortcutRule,
    len: usize,
    values: &HashMap<String, String>,
    dest: Destination,
) {
    // Don't consume counters for an automatic match superseded by later typing.
    if len > 0 && !state.lock().is_ok_and(|d| dest.current(&d, true)) {
        return;
    }
    if dest.matches() && !guard::confirm(state, dest, len > 0) {
        if len == 0 {
            manual(
                app,
                "Вставка отменена. Поле защищено, изменилось или Windows не подтвердила его тип."
                    .into(),
                "",
            );
        }
        return;
    }
    let valid = || guard::confirm(state, dest, len > 0);
    let Some(selected) = rule.contents.first() else {
        return;
    };
    // Only read the clipboard when expansion actually reaches a clipboard token.
    // A probe is side-effect free and does not reserve counter values.
    let (vars,options) = match state.lock() {
        Ok(d) => (d.vars.clone(),d.privacy.options),
        Err(_) => return,
    };
    if !privacy::access(selected,&vars).allowed(options) {
        manual(app,privacy::BLOCKED.into(),"");
        return;
    }
    if !rules::valid_template(selected, &vars, true) {
        manual(
            app,
            "Шаблон изменился или содержит ошибку. Проверьте переменные.".into(),
            "",
        );
        return;
    }
    let mut probe = ExpandCtx::preview(values.clone(), String::new(), vars, HashMap::new());
    expand_template(selected, &mut probe);
    let clip = if probe.used_clip {
        match delivery::clip() {
            Ok(v) => v,
            Err(e) => {
                manual(app, e, "");
                return;
            }
        }
    } else {
        String::new()
    };
    if dest.copy_only {
        let mut ctx = ExpandCtx::preview(values.clone(), clip, probe.vars, HashMap::new());
        ctx.slots = Some(preview::Slots::default());
        let (mut text, _) = expand_template(selected, &mut ctx);
        if !usable(&text) {
            manual(
                app,
                "После подстановки нет текста для копирования.".into(),
                "",
            );
            return;
        }
        if rule.add_space {
            text.push(' ')
        }
        let Some((display, ticket)) = ctx.slots.take().and_then(|v| v.finish(&text)) else {
            manual(app, "Не удалось подготовить счётчики.".into(), "");
            return;
        };
        if let Ok(mut d) = state.lock() {
            d.preview_ticket = ticket
        } else {
            return;
        }
        let _ = app.emit_to("main", "phrase-preview", display);
        show_window_label(app, "main");
        return;
    }
    let (vars, reserved) = match persistence::reserve(app, selected) {
        Ok(v) => v,
        Err(e) => {
            let _ = app.emit_to("main", "storage-error", e);
            return;
        }
    };
    let mut ctx = ExpandCtx::new(values.clone(), clip, vars, reserved);
    let (mut text, cursor) = expand_template(selected, &mut ctx);
    if ctx.used_clip && !probe.used_clip {
        manual(app, delivery::LOST.into(), "");
        return;
    }
    if !usable(&text) {
        manual(
            app,
            "Шаблон дал пустой текст. Сокращение сохранено.".into(),
            "",
        );
        return;
    }
    if rule.add_space {
        text.push(' ')
    }
    let left = cursor.map_or(0, |n| n + usize::from(rule.add_space));
    let epoch = || state.lock().map_or(u64::MAX, |d| d.generation);
    if let Err(e) = delivery::insert(
        &text, len, left, &rule.screenshots, valid, || dest.matches(), epoch,
    ) {
        manual(app, e, &text);
        return;
    }
    let _ = app.emit_to("main", "insertion-complete", ());
    if let Err(e) = persistence::record(app, rule, text.chars().count() as u64) {
        let _ = app.emit_to("main", "storage-error", e);
    }
}

fn return_from(app: &AppHandle, label: &str, mut dest: Destination) -> Destination {
    #[cfg(windows)]
    if !delivery::return_from(app, label, dest.target) {
        dest.target = None
    }
    dest
}

/// Единая точка запуска разворачивания: из глобального слушателя, из picker и из ask.
/// Если в тексте есть {{ask:...}} и значения ещё не заполнены — открывает окно ask.
fn request_expansion(
    app: &AppHandle,
    state: &AppState,
    rule: ShortcutRule,
    trigger_len: usize,
    values: Option<HashMap<String, String>>,
    dest: Destination,
) {
    // A delayed automatic match must not open a dialog after new input.
    if trigger_len > 0
        && values.is_none()
        && (!dest.matches() || !state.lock().is_ok_and(|d| dest.current(&d, true)))
    {
        return;
    }
    // On submit the pending rule already holds the chosen variant.
    let rule = if values.is_none() {
        let vars = match state.lock() {
            Ok(d) => d.vars.clone(),
            Err(_) => return,
        };
        let Some(chosen) = choose_variant(rule, &vars) else {
            #[cfg(windows)]
            manual(
                app,
                "Нет подходящего варианта. Проверьте текст, поля формы и форматы переменных."
                    .into(),
                "",
            );
            return;
        };
        chosen
    } else {
        rule
    };
    // Ask-метки правила + значений переменных, на которые оно ссылается
    // (общая логика с бейджем «форма» в picker — collect_ask_labels).
    // После submit_ask значения уже заполнены — метки не нужны.
    let labels: Vec<String> = if values.is_none() {
        match state.lock() {
            Ok(data) => collect_ask_labels(&rule, &data.vars),
            Err(_) => collect_ask_labels(&rule, &HashMap::new()),
        }
    } else {
        Vec::new()
    };

    if values.is_none() && !labels.is_empty() {
        let request_id = REQUEST_COUNTER.fetch_add(1, Ordering::SeqCst);

        {
            let Ok(mut data) = state.lock() else { return };
            data.pending_asks.clear();
            data.pending_asks.insert(
                request_id,
                PendingAsk {
                    rule,
                    trigger_len,
                    dest,
                },
            );
        }
        show_window_label(app, "ask");
        let _ = app.emit(
            "ask-request",
            serde_json::json!({
                "requestId": request_id,
                "labels": labels,
            }),
        );
        return;
    }

    let values = values.unwrap_or_default();
    let state_c = Arc::clone(state);
    let app_c = app.clone();
    let Some(ticket) = persistence::Insertion::start(app) else {
        return;
    };
    thread::spawn(move || {
        let _ticket = ticket;
        let Ok(_serial) = INSERT_LOCK.lock() else {
            return;
        };
        #[cfg(windows)]
        {
            for _ in 0..15 {
                if dest.matches() {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            execute_replacement(&app_c, &state_c, &rule, trigger_len, &values, dest);
        }
        #[cfg(not(windows))]
        if state_c
            .lock()
            .is_ok_and(|d| dest.current(&d, trigger_len > 0))
        {
            legacy_input::execute_replacement(&app_c, &state_c, &rule, trigger_len, &values, None);
        }
    });
}

// --- PICKER: КОМАНДЫ И ОТКРЫТИЕ ---

#[tauri::command]
fn picker_copy_only(state: tauri::State<AppState>) -> bool {
    state.lock().ok().and_then(|d| d.pending_foreground).is_some_and(|d| d.copy_only)
}

fn open_picker_internal(app: &AppHandle, from_menu: bool) {
    // Запоминаем текущее foreground-окно, чтобы вернуть туда фокус после вставки.
    // Если picker уже открыт — не перезаписываем (иначе запомнили бы сами себя).
    let already_visible = app
        .get_webview_window("picker")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if !already_visible {
        if let Ok(mut data) = app.state::<AppState>().lock() {
            data.buffer.clear();
            data.generation = data.generation.wrapping_add(1);
            data.pending_foreground = Some(Destination {
                copy_only: cfg!(windows) && from_menu,
                target: if from_menu { None } else { capture() },
                generation: data.generation,
            });
        }
    }
    show_window_label(app, "picker");
    let _ = app.emit("picker-show", ());
}

// --- ГЛОБАЛЬНЫЙ СЛУШАТЕЛЬ ВВОДА ---

/// Клавиши, нажатие которых сбрасывает буфер: текст «до» них уже не склеится
/// с текстом «после» (Enter, Tab, стрелки, навигация, Escape, клик мыши).
fn is_buffer_reset_key(key: &RdevKey) -> bool {
    use RdevKey::*;
    matches!(
        key,
        Return
            | Tab
            | Escape
            | UpArrow
            | DownArrow
            | LeftArrow
            | RightArrow
            | Home
            | End
            | PageUp
            | PageDown
            | Delete
            | Insert
    )
}

/// После такой паузы ввода буфер считается устаревшим и сбрасывается:
/// старый «хвост» не должен склеиваться с новым текстом в ложный триггер.
const BUFFER_IDLE_TIMEOUT: Duration = Duration::from_secs(4);

/// Модификаторы: пока хоть один зажат, набор текста не отслеживается.
fn is_modifier_key(key: RdevKey) -> bool {
    use RdevKey::*;
    if matches!(
        key,
        ControlLeft | ControlRight | Alt | AltGr | MetaLeft | MetaRight
    ) {
        return true;
    }
    // rdev 0.5.3 на Windows не маппит VK 92 (правая Win) и отдаёт Unknown(92).
    // На других ОС этот код не замаплен ни за какой клавишей, поэтому
    // ограничиваем ветку Windows (review m8).
    #[cfg(target_os = "windows")]
    if key == Unknown(92) {
        return true;
    }
    false
}

/// Защита от «залипшего» модификатора: если KeyRelease потерян (переключение
/// фокуса, пропуск события rdev), считаем модификатор отпущенным по таймауту.
const MODIFIER_STUCK_TIMEOUT: Duration = Duration::from_secs(10);

/// Есть ли реально зажатые модификаторы (с очисткой протухших записей).
fn has_active_modifiers(data: &mut AppStateData) -> bool {
    let now = Instant::now();
    data.modifiers
        .retain(|_, pressed_at| now.duration_since(*pressed_at) <= MODIFIER_STUCK_TIMEOUT);
    !data.modifiers.is_empty()
}

fn callback(event: Event, state: &AppState, app: &AppHandle) {
    if matches!(event.event_type,EventType::KeyPress(_)){
        if let Ok(mut d)=state.lock(){d.input.key_seen();}
    }
    #[cfg(windows)]
    if delivery::observe(&event.event_type) { return; }
    // VK_PACKET is the Unicode input we generate. Never match it recursively.
    #[cfg(windows)]
    if matches!(event.event_type, EventType::KeyPress(RdevKey::Unknown(231))) {
        return;
    }
    if matches!(
        event.event_type,
        EventType::ButtonPress(_) | EventType::KeyPress(_)
    ) {
        let target = capture();
        let Ok(mut d) = state.lock() else { return };
        #[cfg(windows)]
        if matches!(event.event_type,EventType::ButtonPress(_)|EventType::KeyPress(RdevKey::Tab|RdevKey::Return|RdevKey::Escape)){
            d.input.focus_may_change();
        }
        if target != d.typing_target {
            d.buffer.clear();
            d.typing_target = target;
        }
        // Panel navigation is part of the pending operation. External input cancels it.
        #[cfg(windows)]
        let internal = delivery::our_window();
        #[cfg(not(windows))]
        let internal = !d.focused_windows.is_empty();
        if !internal {
            d.generation = d.generation.wrapping_add(1);
        }
        #[cfg(windows)]
        if internal || target.is_none() || !d.input.track(target) {
            d.buffer.clear();
            return;
        }
    }
    // Клик мыши — новая позиция курсора, буфер больше не актуален
    if let EventType::ButtonPress(_) = event.event_type {
        if let Ok(mut data) = state.lock() {
            data.buffer.clear();
        }
        return;
    }

    // Отпускание модификатора — снимаем «зажатость»
    if let EventType::KeyRelease(rel_key) = event.event_type {
        if is_modifier_key(rel_key) {
            if let Ok(mut data) = state.lock() {
                data.modifiers.remove(&rel_key);
            }
        }
        return;
    }

    let EventType::KeyPress(key) = event.event_type else {
        return;
    };

    // Нажатие модификатора: запоминаем момент и сбрасываем буфер (Ctrl+C — не набор текста)
    if is_modifier_key(key) {
        if let Ok(mut data) = state.lock() {
            data.modifiers.insert(key, Instant::now());
            data.buffer.clear();
        }
        return;
    }

    {
        let Ok(mut data) = state.lock() else { return };
        if data.is_paused || !data.focused_windows.is_empty() {
            return;
        }
        // Пока держат Ctrl/Alt/Meta — символы игнорируем (это хоткеи, не набор текста)
        if has_active_modifiers(&mut data) {
            return;
        }
    }

    if key == RdevKey::Backspace {
        if let Ok(mut data) = state.lock() {
            // Backspace после долгой паузы относится уже к другому вводу —
            // устаревший хвост сбрасываем, а не «омолаживаем» (review m2)
            let now = Instant::now();
            if let Some(last) = data.last_input {
                if !data.buffer.is_empty() && now.duration_since(last) > BUFFER_IDLE_TIMEOUT {
                    data.buffer.clear();
                }
            }
            data.buffer.pop();
            data.last_input = Some(now);
        }
        return;
    }

    // Спецклавиши (Enter/Tab/стрелки...) разрывают «слово» — сбрасываем буфер
    if is_buffer_reset_key(&key) {
        if let Ok(mut data) = state.lock() {
            data.buffer.clear();
            data.last_input = None;
        }
        return;
    }

    let Some(char_string) = event.name else {
        return;
    };

    let mut matched_rule = None;

    {
        let Ok(mut data) = state.lock() else { return };

        // Сброс буфера по таймауту бездействия
        let now = Instant::now();
        if let Some(last) = data.last_input {
            if !data.buffer.is_empty() && now.duration_since(last) > BUFFER_IDLE_TIMEOUT {
                data.buffer.clear();
            }
        }
        data.last_input = Some(now);

        data.buffer.push_str(&char_string);

        // Скользящее окно: храним только хвост буфера
        let buf_len = data.buffer.chars().count();
        if buf_len > BUFFER_LIMIT_CHARS {
            let new_buffer: String = data
                .buffer
                .chars()
                .skip(buf_len - BUFFER_LIMIT_CHARS)
                .collect();
            data.buffer = new_buffer;
        }

        if let Some((rule, actual_trigger)) = find_match(&data.rules, &data.buffer) {
            matched_rule = Some((
                rule.clone(),
                actual_trigger,
                Destination {
                    copy_only: false,
                    target: data.typing_target,
                    generation: data.generation,
                },
            ));
        }
    }

    if let Some((rule, actual_trigger, dest)) = matched_rule {
        let state_clone = Arc::clone(state);
        let app_clone = app.clone();
        thread::spawn(move || {
            // Stop stale timers early, including a temporary switch away and back.
            let started = Instant::now();
            let delay = Duration::from_millis(rule.delay);
            while started.elapsed() < delay {
                thread::sleep(
                    delay
                        .saturating_sub(started.elapsed())
                        .min(Duration::from_millis(40)),
                );
                if !dest.matches() || !state_clone.lock().is_ok_and(|d| dest.current(&d, true)) {
                    return;
                }
            }
            let proceed = match state_clone.lock() {
                Ok(mut d) => {
                    if dest.current(&d, true) && dest.matches() && d.focused_windows.is_empty() {
                        d.buffer.clear();
                        true
                    } else {
                        false
                    }
                }
                Err(_) => false,
            };
            if proceed {
                #[cfg(windows)]
                if !guard::confirm(&state_clone,dest,true){return}
                request_expansion(
                    &app_clone,
                    &state_clone,
                    rule,
                    actual_trigger.chars().count(),
                    None,
                    dest,
                );
            }
        });
    }
}

// --- ТАУРИ-КОМАНДЫ ---

/// Иконка трея для состояния паузы (IDEAS.md §3): базовая иконка затемняется,
/// поверх рисуется красная антидиагональ — состояние видно с одного взгляда.
/// Генерируется один раз при старте (make_paused_icon в setup), а не на каждое
/// переключение: попиксельный проход по 256×256 не должен тормозить хоткей.
fn make_paused_icon(base: &tauri::image::Image<'_>) -> tauri::image::Image<'static> {
    let (w32, h32) = (base.width(), base.height());
    let (w, h) = (w32 as usize, h32 as usize);
    let mut out = base.rgba().to_vec();
    // Затемнение: ~55% яркости
    for px in out.chunks_exact_mut(4) {
        px[0] = (u16::from(px[0]) * 55 / 100) as u8;
        px[1] = (u16::from(px[1]) * 55 / 100) as u8;
        px[2] = (u16::from(px[2]) * 55 / 100) as u8;
    }
    // Красная черта вдоль антидиагонали (x + y = w), толщина ~w/8.
    // Перпендикулярное расстояние до линии: |x+y-w|/√2 ≤ thickness/2,
    // в целых числах: d·100 ≤ thickness·71 (√2/2 ≈ 0.707)
    let thickness = (w / 8).max(2);
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            if out[idx + 3] == 0 {
                continue; // полностью прозрачный пиксель не трогаем
            }
            let d = (x + y).abs_diff(w);
            if d * 100 <= thickness * 71 {
                out[idx] = 224;
                out[idx + 1] = 40;
                out[idx + 2] = 40;
            }
        }
    }
    tauri::image::Image::new_owned(out, w32, h32)
}

/// Единая точка переключения паузы: трей-меню, команда toggle_pause и
/// глобальный хоткей. Синхронизирует текст пункта трей-меню, иконку трея
/// и рассылает pause-status всем окнам. Без unwrap: отравленный mutex не
/// роняет приложение.
fn toggle_pause_internal(app: &AppHandle, state: &AppState) -> bool {
    let (paused, item, paused_icon) = {
        let Ok(mut data) = state.lock() else { return false };
        data.is_paused = !data.is_paused;
        #[cfg(windows)] delivery::cancel_render();
        data.buffer.clear();data.generation=data.generation.wrapping_add(1);
        (data.is_paused, data.pause_menu_item.clone(), data.paused_tray_icon.clone())
    };
    if let Some(item) = item {
        let _ = item.set_text(if paused { "Возобновить" } else { "Приостановить" });
    }
    // Иконка трея отражает состояние (IDEAS.md §3): пауза — затемнённая
    // иконка с красной чертой, иначе — стандартная
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let icon = if paused {
            paused_icon.as_ref().or_else(|| app.default_window_icon())
        } else {
            app.default_window_icon()
        };
        if let Some(icon) = icon {
            let _ = tray.set_icon(Some(icon.clone()));
        }
        let _ = tray.set_tooltip(Some(if paused { "Шустропись — пауза" } else { "Шустропись" }));
    }
    let _ = app.emit("pause-status", paused);
    paused
}

// --- ЭКСПОРТ / ИМПОРТ (IDEAS.md §1.6, уровень 1) ---

/// Формат файла экспорта: правила + папки (привязки folderId без папок
/// были бы потеряны). Правила в корзине (isDeleted) не экспортируются.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportData {
    #[serde(default)]
    app: String,
    #[serde(default = "default_export_version")]
    version: u32,
    #[serde(default)]
    exported_at: String,
    #[serde(default)]
    folders: Vec<Folder>,
    rules: Vec<ShortcutRule>,
}

fn default_export_version() -> u32 { 1 }

/// Результат импорта для отчёта пользователю.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ImportReport {
    folders_added: usize,
    rules_added: usize,
    rules_skipped: usize,
}

/// Слияние импорта (чистая функция, покрыта тестами):
/// - папки сопоставляются по имени (регистронезависимо): существующая
///   папка переиспользуется, правила перепривязываются к её id;
/// - правила дедуплицируются по id: повторный импорт того же файла
///   ничего не дублирует;
/// - folderId без соответствия в импорте обнуляется («Без папки») —
///   «висячие» ссылки не создаём.
fn merge_import(
    folders: &mut Vec<Folder>,
    rules: &mut Vec<ShortcutRule>,
    import_folders: Vec<Folder>,
    import_rules: Vec<ShortcutRule>,
) -> ImportReport {
    // Маппинг id папок из файла -> id папок в текущих данных
    let mut id_map: HashMap<String, String> = HashMap::new();
    let mut folders_added = 0;
    for f in import_folders {
        // Лимит имени — как в sync_folders (200 символов), иначе следующее
        // автосохранение отклонило бы весь список папок
        let name: String = f.name.trim().chars().take(200).collect();
        if name.is_empty() {
            continue;
        }
        if let Some(existing) = folders
            .iter()
            .find(|x| x.name.to_lowercase() == name.to_lowercase())
        {
            id_map.insert(f.id.clone(), existing.id.clone());
            continue;
        }
        // Id уже занят другой папкой (локальной или ранее отображённой из
        // этого же файла) — генерируем новый; иначе сохраняем исходный
        // (повторный импорт того же файла сопоставит папки по id)
        let taken = folders.iter().any(|x| x.id == f.id)
            || id_map.values().any(|v| v == &f.id);
        let new_id = if taken { random_uuid_v4() } else { f.id.clone() };
        id_map.insert(f.id.clone(), new_id.clone());
        folders.push(Folder { id: new_id, name });
        folders_added += 1;
    }

    let mut rules_added = 0;
    let mut rules_skipped = 0;
    for mut r in import_rules {
        if rules.iter().any(|x| x.id == r.id) {
            rules_skipped += 1;
            continue;
        }
        r.folder_id = r.folder_id.as_ref().and_then(|fid| id_map.get(fid).cloned());
        r.is_deleted = false;
        rules.push(r);
        rules_added += 1;
    }
    ImportReport { folders_added, rules_added, rules_skipped }
}

#[tauri::command]
fn hide_window(app: AppHandle, state: tauri::State<AppState>) {
    hide_window_label(&app, "main", state.inner());
    // Меню «Свернуть в трей» — та же однократная подсказка, что и при
    // закрытии окна крестиком (единое поведение всех путей в трей)
    show_tray_hint_once(&app);
}

#[tauri::command]
fn toggle_pause(app: AppHandle, state: tauri::State<AppState>) -> bool {
    toggle_pause_internal(&app, state.inner())
}

#[tauri::command]
fn get_pause_status(state: tauri::State<AppState>) -> bool {
    state.lock().map(|d| d.is_paused).unwrap_or(false)
}

#[tauri::command]
fn get_picker_rules(state: tauri::State<AppState>) -> Vec<PickerRule> {
    let Ok(data) = state.lock() else {
        return vec![];
    };
    data.rules
        .iter()
        .filter(|r| {
            !r.is_deleted
                && r.activation != "typo"
                && r.contents
                    .iter()
                    .any(|v| rules::valid_template(v, &data.vars, true))
        })
        .map(|r| PickerRule {
            id: r.id.clone(),
            trigger: r.trigger.clone(),
            activation: r.activation.clone(),
            description: r.description.clone(),
            has_ask: !collect_ask_labels(r, &data.vars).is_empty(),
            variants: r
                .contents
                .iter()
                .filter(|v| rules::valid_template(v, &data.vars, true))
                .count(),
            folder_name: r
                .folder_id
                .as_ref()
                .and_then(|fid| data.folders.iter().find(|f| &f.id == fid))
                .map(|f| f.name.clone()),
        })
        .collect()
}

// --- ПАПКИ (PLAN.md 4.1) ---

fn validate_folders(folders:&[Folder])->Result<(),String>{
    // Валидация: непустое имя, уникальные id и имена (регистронезависимо)
    let mut ids: HashSet<String> = HashSet::new();
    let mut names: HashSet<String> = HashSet::new();
    for f in folders {
        let name = f.name.trim();
        if name.is_empty() {
            return Err("Имя папки не может быть пустым".to_string());
        }
        if name.chars().count() > 200 {
            return Err("Имя папки слишком длинное (максимум 200 символов)".to_string());
        }
        if !ids.insert(f.id.clone()) {
            return Err(format!("Повторяющийся идентификатор папки: {}", f.id));
        }
        if !names.insert(name.to_lowercase()) {
            return Err(format!("Папка «{}» уже существует", name));
        }
    }
 Ok(())
}
fn validate_vars(vars:&[UserVar])->Result<(),String>{
    // Валидация (review F5): непустое имя; дубликаты имён и id запрещены;
    // имя не должно содержать «{{»/«}}» (сломало бы разбор токена)
    // и совпадать со встроенным токеном (зеркалит isBadName в VariablesModal —
    // иначе имя, введённое правкой строки, сохранится, но никогда не сработает)
    let mut names: HashSet<String> = HashSet::new();
    let mut ids: HashSet<String> = HashSet::new();
    for v in vars {
        let name = v.name.trim();
        if name.is_empty() {
            return Err("Имя переменной не может быть пустым".to_string());
        }
        // chars(), не len(): UI-лимит maxlength=100 — символы, байтовая
        // метрика отклонила бы кириллические имена >50 символов (review F5-residual)
        if name.chars().count() > 100 {
            return Err("Имя переменной слишком длинное (максимум 100 символов)".to_string());
        }
        if name.contains("{{") || name.contains("}}") {
            return Err(format!("Имя «{}» не должно содержать «{{{{» или «}}}}»", name));
        }
        if is_builtin_token_name(name) {
            return Err(format!("«{}» — имя встроенного токена, переменная не сработает", name));
        }
        if !names.insert(name.to_lowercase()) {
            return Err(format!("Переменная «{}» уже существует", name));
        }
        if !ids.insert(v.id.clone()) {
            return Err(format!("Повторяющийся идентификатор переменной: {}", v.id));
        }
    }
 Ok(())
}

#[tauri::command]
fn expand_preview(state: tauri::State<AppState>, text: String) -> String {
    let Ok(d) = state.lock() else { return text };
    if !privacy::access(&text,&d.vars).allowed(d.privacy.options){return privacy::BLOCKED.into()}
    let mut ctx = ExpandCtx::preview(HashMap::new(), "[буфер обмена]".to_string(), d.vars.clone(), d.counters.clone());
    let (out, _) = expand_template(&text, &mut ctx);
    out
}

#[tauri::command]
fn picker_select(app: AppHandle, state: tauri::State<AppState>, rule_id: String) {
    let Some((dest, rule)) = state.lock().ok().and_then(|mut d| {
        let dest = d.pending_foreground.take()?;
        let rule = d
            .rules
            .iter()
            .find(|r| r.id == rule_id && !r.is_deleted)?
            .clone();
        Some((dest, rule))
    }) else {
        return;
    };
    let dest = return_from(&app, "picker", dest);
    hide_window_label(&app, "picker", state.inner());
    request_expansion(&app, state.inner(), rule, 0, None, dest);
}

#[tauri::command]
fn picker_close(app: AppHandle, state: tauri::State<AppState>) {
    let dest = state
        .lock()
        .ok()
        .and_then(|mut d| d.pending_foreground.take());
    if let Some(dest) = dest {
        return_from(&app, "picker", dest);
        hide_window_label(&app, "picker", state.inner());
    }
}

#[tauri::command]
fn open_picker(app: AppHandle) {
    open_picker_internal(&app, true);
}

#[tauri::command]
fn registered_shortcuts(app:AppHandle,state:tauri::State<AppState>)->Result<(String,String),String>{
    let d=state.lock().map_err(|_|"Input state unavailable")?;
    let actual=|s:&str|if !s.is_empty()&&app.global_shortcut().is_registered(s){s.to_owned()}else{String::new()};
    Ok((actual(&d.picker_shortcut),actual(d.pause_shortcut.as_deref().unwrap_or(""))))
}

fn change_shortcut(app:&AppHandle,state:&AppState,pause:bool,new:&str)->Result<(),String>{
    let new=new.trim();
    let parsed=if pause&&new.is_empty(){None}else{Some(new.parse::<Shortcut>().map_err(|e|format!("{new} — {e}"))?)};
    let (old,other)={
        let d=state.lock().map_err(|_|"Input state unavailable")?;
        if pause{(d.pause_shortcut.clone().unwrap_or_default(),d.picker_shortcut.parse::<Shortcut>().ok())}
        else{(d.picker_shortcut.clone(),d.pause_shortcut_parsed)}
    };
    if parsed.is_some() && parsed==other{return Err(format!("«{new}» уже назначено другому действию"))}
    let gs=app.global_shortcut();
    let added=parsed.is_some()&&!gs.is_registered(new);
    if added{gs.register(new).map_err(|e|format!("«{new}» — {e}"))?;}
    if !old.is_empty() && old.parse::<Shortcut>().ok()!=parsed && gs.is_registered(old.as_str()){
        if let Err(e)=gs.unregister(old.as_str()){
            if added {gs.unregister(new).map_err(|rollback|format!("{e}. {rollback}"))?;}
            return Err(format!("«{old}» — {e}"));
        }
    }
    let mut d=state.lock().map_err(|_|"Input state unavailable")?;
    if pause{d.pause_shortcut=parsed.map(|_|new.to_owned());d.pause_shortcut_parsed=parsed;}
    else{d.picker_shortcut=new.to_owned();}
    Ok(())
}
#[tauri::command]
fn set_picker_shortcut(app:AppHandle,state:tauri::State<AppState>,shortcut:String)->Result<(),String>{
    change_shortcut(&app,state.inner(),false,&shortcut)
}
#[tauri::command]
fn set_pause_shortcut(app:AppHandle,state:tauri::State<AppState>,shortcut:Option<String>)->Result<(),String>{
    change_shortcut(&app,state.inner(),true,shortcut.as_deref().unwrap_or(""))
}

#[tauri::command]
fn submit_ask(
    app: AppHandle,
    state: tauri::State<AppState>,
    request_id: u64,
    values: HashMap<String, String>,
) {
    let pending = match state.lock() {
        Ok(mut d) => d.pending_asks.remove(&request_id),
        Err(_) => None,
    };
    if let Some(p) = pending {
        let dest = return_from(&app, "ask", p.dest);
        hide_window_label(&app, "ask", state.inner());
        request_expansion(
            &app,
            state.inner(),
            p.rule,
            p.trigger_len,
            Some(values),
            dest,
        );
    }
}

#[tauri::command]
fn cancel_ask(app: AppHandle, state: tauri::State<AppState>, request_id: u64) {
    let pending = match state.lock() {
        Ok(mut d) => d.pending_asks.remove(&request_id),
        Err(_) => None,
    };
    if let Some(p) = pending {
        return_from(&app, "ask", p.dest);
        hide_window_label(&app, "ask", state.inner());
    }
}

#[tauri::command]
fn get_stats(state: tauri::State<AppState>) -> StatsPayload {
    let Ok(data) = state.lock() else {
        return StatsPayload { total_count: 0, total_chars: 0, total_seconds: 0, rules: vec![] };
    };
    let mut rules: Vec<RuleStatOut> = data
        .stats
        .per_rule
        .iter()
        .map(|(id, s)| RuleStatOut {
            id: id.clone(),
            trigger: s.trigger.clone(),
            description: s.description.clone(),
            count: s.count,
            chars: s.chars,
        })
        .collect();
    rules.sort_by(|a, b| b.count.cmp(&a.count).then(b.chars.cmp(&a.chars)));
    let total_count: u64 = rules.iter().map(|r| r.count).sum();
    let total_chars: u64 = rules.iter().map(|r| r.chars).sum();
    // ~180 символов в минуту = 3 символа в секунду
    StatsPayload { total_count, total_chars, total_seconds: total_chars / 3, rules }
}

#[tauri::command]
fn get_glass_status(state: tauri::State<AppState>) -> bool {
    state.lock().map(|d| d.glass_ok).unwrap_or(false)
}

// --- НАТИВНЫЕ ЭФФЕКТЫ ОКОН ---

/// Применяет или снимает нативный эффект стекла на конкретном окне.
/// `dark` синхронизирует тон Mica с темой приложения: без этого на Windows
/// тёмная тема даёт «половину тёмного, половину светлого» (системный Mica
/// светлый, панели приложения тёмные).
fn apply_glass(window: &WebviewWindow, enabled: bool, dark: Option<bool>) -> bool {
    #[cfg(target_os = "windows")]
    {
        if !enabled {
            // Снимаем все возможные эффекты, окно становится непрозрачным
            let _ = window_vibrancy::clear_mica(window);
            let _ = window_vibrancy::clear_acrylic(window);
            return false;
        }
        // Windows 11: Mica с тоном темы (None = системный тон — согласуется
        // с prefers-color-scheme в режиме «системная», review F1);
        // Windows 10: fallback на тонированный Acrylic
        if window_vibrancy::apply_mica(window, dark).is_ok() {
            return true;
        }
        let _ = window_vibrancy::clear_mica(window);
        // В системном режиме для Acrylic берём светлую тонировку:
        // определить тон ОС отсюда надёжно нельзя, а Mica на Win10 всё равно недоступен
        let color = match dark {
            Some(true) => Some((32, 32, 32, 180)),
            _ => Some((245, 245, 245, 180)),
        };
        return window_vibrancy::apply_acrylic(window, color).is_ok();
    }
    #[cfg(target_os = "macos")]
    {
        // clear перед apply: библиотека каждый раз добавляет новый NSVisualEffectView,
        // без clear они накапливаются при смене темы (review F2)
        let _ = window_vibrancy::clear_vibrancy(window);
        if !enabled {
            return false;
        }
        return window_vibrancy::apply_vibrancy(
            window,
            window_vibrancy::NSVisualEffectMaterial::UnderWindowBackground,
            None,
            Some(12.0),
        )
        .is_ok();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (window, enabled, dark);
        false
    }
}

/// Переприменяет стекло на всех окнах (main/picker/ask) и синхронизирует
/// системную тему окна (заголовок/рамка/prefers-color-scheme) с темой приложения.
fn refresh_glass(app: &AppHandle, state: &AppState) {
    let (enabled, theme_dark) = match state.lock() {
        Ok(d) => (d.glass_enabled, d.theme_dark),
        Err(_) => return,
    };

    // Some(Dark/Light) — явная тема; None — «системная»: webview следует ОС,
    // иначе set_theme ломает matchMedia в режиме «Системная» (review F1)
    let theme = theme_dark.map(|d| if d { tauri::Theme::Dark } else { tauri::Theme::Light });

    let mut glass_ok = false;
    for label in ["main", "picker", "ask"] {
        let Some(window) = app.get_webview_window(label) else { continue };
        let _ = window.set_theme(theme);
        if apply_glass(&window, enabled, theme_dark) && label == "main" {
            glass_ok = true;
        }
    }

    if let Ok(mut d) = state.lock() {
        d.glass_ok = glass_ok;
    }
    let _ = app.emit("glass-status", glass_ok);
}

#[tauri::command]
fn set_glass_enabled(app: AppHandle, state: tauri::State<AppState>, enabled: bool) {
    {
        let Ok(mut d) = state.lock() else { return };
        d.glass_enabled = enabled;
        // Сбрасываем статус: если стекло выключили — main точно без эффекта
        if !enabled {
            d.glass_ok = false;
        }
    }
    refresh_glass(&app, state.inner());
}

#[tauri::command]
fn set_dark_theme(app: AppHandle, state: tauri::State<AppState>, dark: Option<bool>) {
    {
        let Ok(mut d) = state.lock() else { return };
        d.theme_dark = dark;
    }
    refresh_glass(&app, state.inner());
}

// --- ТОЧКА ВХОДА ---

fn main() {
    tauri::Builder::default()
        // ВАЖНО: single-instance должен регистрироваться первым плагином.
        // Второй запуск приложения закрывается, а основное окно показывается.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![])))
        // Размер/позиция/состояние главного окна переживают перезапуск.
        // picker/ask исключены: у них фиксированная геометрия и center:true —
        // сохранённое состояние ломало бы позиционирование всплывающих окон.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_denylist(&["picker", "ask"])
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        // Системные уведомления: однократная подсказка «программа в трее»
        // (Rust-сторона; capability для webview не требуется)
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    // Диспетчер глобальных клавиш: пауза — если сочетание
                    // совпало с назначенным (сравниваем распарсенные Shortcut,
                    // не строки), иначе — панель фраз. Guard создаётся и
                    // уничтожается внутри map: State из try_state — временный.
                    let is_pause = app
                        .try_state::<AppState>()
                        .map(|st| {
                            st.lock()
                                .ok()
                                .and_then(|d| d.pause_shortcut_parsed)
                                .map(|p| p == *shortcut)
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if is_pause {
                        if let Some(st) = app.try_state::<AppState>() {
                            toggle_pause_internal(app, st.inner());
                        }
                    } else if app.try_state::<AppState>().is_some_and(|s|s.lock().is_ok_and(|d|d.picker_shortcut.parse::<Shortcut>().ok().as_ref()==Some(shortcut))) {
                        open_picker_internal(app, false);
                    }
                })
                .build(),
        )
        .setup(|app| {
            if !cfg!(debug_assertions) && app.config().identifier == "com.smarttyper.desktop" {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            app.manage(updates::Offers::default());
            app.manage(Mutex::new(storage::Disk::new(app.path().app_data_dir()?)));
            let initial_rules=Vec::new();
            let folders=Vec::new();
            let raw_vars=Vec::new();
            let vars=HashMap::new();
            let stats=UsageStats::default();
            let counters=HashMap::new();
            let policy_path=app.path().app_data_dir()?.join("input-policy.json");
            let input=guard::Input::new(&policy_path);
            app.manage(guard::File(Mutex::new(policy_path)));
            app.manage(persistence::transfer::Inbox::default());
            let state = AppStateData {
                privacy: privacy::Settings::load(&app.path().app_data_dir()?),
                input,
                rules: initial_rules,
                folders,
                buffer: String::new(),
                is_paused: false,
                focused_windows: HashSet::new(),
                pending_foreground: None,
                generation:0,typing_target:None,
                preview_ticket: None,
                pending_asks: HashMap::new(),
                stats,
                raw_vars,
                vars,
                counters,
                glass_ok: false,
                // Стекло по умолчанию включено; тему синхронизирует фронтенд
                // при старте командой set_dark_theme (см. main.ts)
                glass_enabled: true,
                theme_dark: None,
                modifiers: HashMap::new(),
                last_input: None,
                picker_shortcut: String::new(),
                pause_shortcut: None,
                pause_shortcut_parsed: None,
                pause_menu_item: None,
                paused_tray_icon: None,
            };
            app.manage(Arc::new(Mutex::new(state)));



            // Нативное стекло применяется не здесь: сохранённые настройки
            // (вкл/выкл, тема) живут во фронтенде (localStorage), и main.ts
            // синхронизирует их командами set_glass_enabled/set_dark_theme
            // при старте, что вызовет refresh_glass для всех окон.

            // The main window registers both saved shortcuts and reports errors.

            let quit_i = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            let show_i = MenuItem::with_id(app, "show", "Настройки", true, None::<&str>)?;
            let picker_i = MenuItem::with_id(app, "picker", "Панель фраз", true, None::<&str>)?;
            let pause_i = MenuItem::with_id(app, "pause_toggle", "Приостановить", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &picker_i, &pause_i, &quit_i])?;

            let tray = TrayIconBuilder::with_id(TRAY_ID)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("Шустропись")
                .build(app)?;

            if let Some(icon) = app.default_window_icon() {
                tray.set_icon(Some(icon.clone()))?;
            }

            // Пункт «Приостановить» — в состояние: toggle_pause_internal
            // синхронизирует его текст из любой точки (трей/команда/хоткей).
            // Иконка паузы генерируется один раз при старте.
            let paused_icon = app.default_window_icon().map(make_paused_icon);
            if let Ok(mut d) = app.state::<AppState>().lock() {
                d.pause_menu_item = Some(pause_i.clone());
                d.paused_tray_icon = paused_icon;
            }

            app.on_menu_event(move |app, event| {
                if event.id() == "pause_toggle" {
                    let state_handle = app.state::<AppState>();
                    toggle_pause_internal(app, state_handle.inner());
                }
                if event.id() == "quit" {
                    show_window_label(app,"main");
                    let _=app.emit_to("main","request-safe-exit",());
                }
                if event.id() == "show" {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                if event.id() == "picker" {
                    open_picker_internal(app, true);
                }
            });

            app.on_tray_icon_event(|app, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
            });

            // Tauri normally opens configured windows before setup. A fast bundled
            // frontend can invoke open_storage while the next WebView is being
            // created. Register all shared state first, then open the windows.
            for config in &app.config().app.windows {
                tauri::WebviewWindowBuilder::from_config(app.handle(), config)?.build()?;
            }

            let state_mutex = app.state::<AppState>().inner().clone();
            let app_handle = app.handle().clone();
            #[cfg(windows)] guard::monitor(state_mutex.clone());
            // Expire the recognition buffer even when no further key arrives or UIA stalls.
            // A pending delayed match already owns its rule and generation.
            let weak=Arc::downgrade(&state_mutex);
            thread::spawn(move ||loop{
                thread::sleep(Duration::from_millis(250));
                let Some(state)=weak.upgrade() else{break};
                let Ok(mut d)=state.lock() else{break};
                if d.last_input.is_some_and(|t|t.elapsed()>=BUFFER_IDLE_TIMEOUT){
                    d.buffer=String::new();
                    d.last_input=None;
                }
            });
            let owner=state_mutex.clone();
            if let Err(e)=thread::Builder::new().name("input-listener".into()).spawn(move || {
                let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||listen(move |event| callback(event, &state_mutex, &app_handle))));
                let message=match result{
                    Ok(Err(e))=>format!("{e:?}"),
                    Ok(Ok(()))=>"Keyboard listener stopped".into(),
                    Err(_)=>"Keyboard listener failed".into()
                };
                guard::listener_failed(&owner,message);
            }){guard::listener_failed(app.state::<AppState>().inner(),e.to_string());}
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            guard::input_status,guard::set_input_policy,registered_shortcuts,
            updates::updates_enabled, updates::check_update, updates::install_update,
            persistence::open_storage,
            persistence::save_rules,
            persistence::sync_vars,
            persistence::retry_storage,
            persistence::finish_exit, clipboard_pending, resolve_clipboard,
            hide_window,
            toggle_pause,
            get_pause_status,
            preview::claim_preview,
            picker_copy_only,
            get_picker_rules,
            picker_select,
            picker_close,
            open_picker,
            set_picker_shortcut,
            set_pause_shortcut,
            submit_ask,
            cancel_ask,
            get_stats,
            persistence::reset_stats,
            get_glass_status,
            set_glass_enabled,
            set_dark_theme,
            expand_preview,
            privacy::privacy_status, privacy::set_privacy, privacy::set_startup,
            persistence::transfer::export_data, persistence::transfer::review_import,
            persistence::transfer::apply_import, persistence::transfer::cancel_import
        ])
        .on_window_event(|window, event| {
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if window.label() == "main" {
                        let _ = window.hide();
                        api.prevent_close();
                        // Первый раз объясняем, куда «исчезла» программа:
                        // системное уведомление видно и при скрытом окне
                        // (in-app тост пользователь бы не увидел). Флаг —
                        // файл в app_data_dir: подсказка строго однократная.
                        show_tray_hint_once(window.app_handle());
                    }
                }
                WindowEvent::Focused(focused) => {
                    let label = window.label().to_string();
                    if let Ok(mut data) = window.state::<AppState>().lock() {
                        if *focused {
                            if label=="main"{data.generation=data.generation.wrapping_add(1);}
                            data.focused_windows.insert(label);
                        } else {
                            data.focused_windows.remove(&label);
                        }
                        data.buffer.clear();
                    }
                }
                WindowEvent::Destroyed => {
                    let label = window.label().to_string();
                    if let Ok(mut data) = window.state::<AppState>().lock() {
                        data.focused_windows.remove(&label);
                    }
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// ============================================================
// ТЕСТЫ ЧИСТОЙ ЛОГИКИ (матчинг триггеров и шаблоны)
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_wait_for_storage_setup() {
        let config: tauri::Config =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = &config.app.windows;
        assert!(windows.iter().any(|w| w.label == "main"));
        for window in windows {
            assert!(!window.create, "{} would start before storage is ready", window.label);
        }
    }

    fn rule(trigger: &str, activation: &str, match_case: bool) -> ShortcutRule {
        ShortcutRule {
            id: format!("id-{}", trigger),
            trigger: trigger.to_string(),
            description: String::new(),
            contents: vec!["replacement".to_string()],
            screenshots: vec![],
            activation: activation.to_string(),
            delay: 0,
            add_space: false,
            match_case,
            use_everywhere: true,
            is_deleted: false,
            folder_id: None,
        }
    }

    /// Контекст для тестов шаблонов: пустые ask-значения/переменные/счётчики.
    fn ctx() -> ExpandCtx {
        ExpandCtx::new(HashMap::new(), String::new(), HashMap::new(), HashMap::new())
    }

    /// Контекст с заданными ask-значениями и буфером обмена.
    fn ctx_with(values: HashMap<String, String>, clip: &str) -> ExpandCtx {
        ExpandCtx::new(values, clip.to_string(), HashMap::new(), HashMap::new())
    }

    // --- find_match: активация префиксами ---

    #[test]
    fn semicolon_activation_matches_with_prefix() {
        let rules = vec![rule("privet", ";", false)];
        let (r, actual) = find_match(&rules, "ok;privet").expect("должно совпасть");
        assert_eq!(r.trigger, "privet");
        assert_eq!(actual, ";privet");
    }

    #[test]
    fn semicolon_activation_does_not_match_without_prefix() {
        let rules = vec![rule("privet", ";", false)];
        assert!(find_match(&rules, "ok privet").is_none());
    }

    #[test]
    fn bang_activation_matches() {
        let rules = vec![rule("hi", "!", false)];
        let (_, actual) = find_match(&rules, "text!hi").unwrap();
        assert_eq!(actual, "!hi");
    }

    #[test]
    fn none_activation_matches_immediately() {
        let rules = vec![rule("hello", "none", false)];
        let (_, actual) = find_match(&rules, "say hello").unwrap();
        assert_eq!(actual, "hello");
    }

    // --- find_match: регистр ---

    #[test]
    fn case_insensitive_by_default() {
        let rules = vec![rule("Privet", ";", false)];
        assert!(find_match(&rules, ";privet").is_some());
        assert!(find_match(&rules, ";PRIVET").is_some());
    }

    #[test]
    fn case_sensitive_when_enabled() {
        let rules = vec![rule("Privet", ";", true)];
        assert!(find_match(&rules, ";Privet").is_some());
        assert!(find_match(&rules, ";privet").is_none());
    }

    // --- find_match: кириллица и unicode ---

    #[test]
    fn cyrillic_trigger_matches() {
        let rules = vec![rule("спс", ";", false)];
        let (r, _) = find_match(&rules, "ок;спс").unwrap();
        assert_eq!(r.trigger, "спс");
    }

    #[test]
    fn unicode_length_counts_chars_not_bytes() {
        let rules = vec![rule("спс", ";", false)];
        let (_, actual) = find_match(&rules, ";спс").unwrap();
        assert_eq!(actual.chars().count(), 4); // ; + 3 буквы, не 7 байт
    }

    // --- find_match: фильтрация правил ---

    #[test]
    fn deleted_rules_ignored() {
        let mut r = rule("privet", ";", false);
        r.is_deleted = true;
        assert!(find_match(&[r], ";privet").is_none());
    }

    #[test]
    fn empty_trigger_ignored() {
        assert!(find_match(&[rule("", ";", false)], ";anything").is_none());
    }

    #[test]
    fn empty_contents_ignored() {
        let mut r = rule("privet", ";", false);
        r.contents = vec![];
        assert!(find_match(&[r], ";privet").is_none());
    }

    #[test]
    fn whitespace_only_contents_ignored() {
        // Незаполненная строка словаря ("" или пробелы) не должна срабатывать:
        // иначе триггер стирается, а вставка пустая (review W1)
        let mut r = rule("привт", "typo", false);
        r.contents = vec![String::new()];
        assert!(find_match(&[r], "привт").is_none());

        let mut r2 = rule("privet", ";", false);
        r2.contents = vec!["".to_string(), "".to_string()];
        assert!(find_match(&[r2], ";privet").is_none());
    }

    #[test]
    fn partially_empty_contents_still_match() {
        // Если хотя бы один непустой вариант есть — правило работает
        let mut r = rule("привт", "typo", false);
        r.contents = vec!["".to_string(), "привет".to_string()];
        assert!(find_match(&[r], "привт").is_some());
    }

    #[test]
    fn longest_matching_rule_wins() {
        let rules = vec![rule("ab", "none", false), rule("b", "none", false)];
        let (r, _) = find_match(&rules, "xab").unwrap();
        assert_eq!(r.trigger, "ab");
    }

    #[test]
    fn ambiguous_rules_never_erase_input() {
        let a = rule("Hi", "!", false);
        let b = rule("!hi", "none", true);
        let short = rule("i", "none", false);
        let rules = [short, a, b];
        assert!(find_match(&rules, "!hi").is_none());
        assert_eq!(find_match(&rules, "!Hi").unwrap().0.trigger, "Hi");
        assert_eq!(find_match(&rules, "i").unwrap().0.trigger, "i");
    }

    #[test]
    fn unicode_case_expansion_never_erases_a_neighbour() {
        for activation in ["none", "typo"] {
            let rules = [rule("i\u{307}", activation, false)];
            assert!(find_match(&rules, "İ").is_none());
            assert!(find_match(&rules, " Иİ").is_none());
            assert!(find_match(&rules, " i\u{307}").is_none());
        }
    }

    #[test]
    fn invalid_directives_are_skipped_before_asking_or_reserving() {
        let vars = HashMap::from([("v".into(), "{{random:999}}".into())]);
        let mut r = rule("x", "!", false);
        r.contents = [
            "{{ask: }}",
            "{{v}}",
            "{{date:%Q}}",
            "{{date+3z}}",
            "{{ask:unfinished",
            "{{literal}} {{random:2}}",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            choose_variant(r, &vars).unwrap().contents,
            ["{{literal}} {{random:2}}"]
        );
        assert!(find_match(&[rule("👩‍💻", "none", true)], "x👩‍💻").is_none());
    }

    #[test]
    fn chosen_variant_alone_defines_the_form() {
        let vars = HashMap::from([("v".into(), "{{ask:Город}}".into())]);
        let mut r = rule("x", "!", false);
        r.contents = vec!["  \t".into(), "{{v}}".into(), "{{ask:Имя}}".into()];
        for _ in 0..20 {
            let chosen = choose_variant(r.clone(), &vars).unwrap();
            assert_eq!(chosen.contents.len(), 1);
            let expected = if chosen.contents[0] == "{{v}}" {
                "Город"
            } else {
                "Имя"
            };
            assert_eq!(collect_ask_labels(&chosen, &vars), [expected]);
        }
        r.contents = vec![" \n\t".into(), "\u{a0}".into(), "bad\0".into()];
        assert!(find_match(&[r.clone()], "!x").is_none());
        assert!(choose_variant(r, &vars).is_none());
        assert!(!usable(" \r\n"));
        assert!(usable("  текст  "));
    }

    #[test]
    fn preview_counts_each_occurrence_without_mutating_the_database() {
        let mut c = ExpandCtx::preview(
            HashMap::new(),
            String::new(),
            HashMap::new(),
            HashMap::from([("a".into(), 9)]),
        );
        for _ in 0..2 {
            assert_eq!(
                expand_template("{{counter:a}} {{counter}} {{counter:a}}", &mut c).0,
                "10 1 11"
            );
        }
        assert_eq!(c.counters["a"], 9);
        c.counters.insert("a".into(), u64::MAX);
        assert!(expand_template("{{counter:a}}", &mut c)
            .0
            .contains("переполнение"));
    }

    // --- typo-режим (граница слова) ---

    #[test]
    fn typo_matches_at_buffer_start() {
        let rules = vec![rule("привт", "typo", false)];
        assert!(find_match(&rules, "привт").is_some());
    }

    #[test]
    fn typo_matches_after_space() {
        let rules = vec![rule("привт", "typo", false)];
        assert!(find_match(&rules, "ок привет привт").is_some());
    }

    #[test]
    fn typo_does_not_match_inside_word() {
        let rules = vec![rule("привт", "typo", false)];
        assert!(find_match(&rules, "суперпривт").is_none());
    }

    #[test]
    fn typo_matches_after_punctuation() {
        let rules = vec![rule("teh", "typo", false)];
        assert!(find_match(&rules, "well, teh").is_some());
    }

    #[test]
    fn typo_underscore_is_word_char() {
        let rules = vec![rule("cat", "typo", false)];
        assert!(find_match(&rules, "my_cat").is_none());
    }

    // --- шаблоны {{...}} ---

    #[test]
    fn expand_date_and_time() {
        let mut ctx = ctx();
        let (text, cursor) = expand_template("сегодня {{date}} в {{time}}", &mut ctx);
        assert!(!text.contains("{{"));
        assert!(text.starts_with("сегодня "));
        assert!(cursor.is_none());
    }

    #[test]
    fn expand_clipboard() {
        let mut ctx = ctx_with(HashMap::new(), "старый текст");
        let (text, _) = expand_template("цитата: {{clipboard}}", &mut ctx);
        assert_eq!(text, "цитата: старый текст");
    }

    #[test]
    fn expand_ask_from_values() {
        let mut values = HashMap::new();
        values.insert("Имя".to_string(), "Иван".to_string());
        let mut ctx = ctx_with(values, "");
        let (text, _) = expand_template("Привет, {{ask:Имя}}!", &mut ctx);
        assert_eq!(text, "Привет, Иван!");
    }

    #[test]
    fn expand_ask_missing_value_becomes_empty() {
        let mut ctx = ctx();
        let (text, _) = expand_template("Привет, {{ask:Имя}}!", &mut ctx);
        assert_eq!(text, "Привет, !");
    }

    #[test]
    fn expand_unknown_token_kept_as_is() {
        let mut ctx = ctx();
        let (text, _) = expand_template("код {{unknown}} тут", &mut ctx);
        assert_eq!(text, "код {{unknown}} тут");
    }

    #[test]
    fn invalid_custom_date_format_does_not_panic() {
        let mut ctx = ctx();
        // %Q — несуществующий спецификатор chrono: Display вернёт Err,
        // format_datetime должен дать заглушку вместо паники (finding C3)
        let (text, _) = expand_template("[{{date: %Q}}]", &mut ctx);
        assert!(text.contains("неверный формат"));
    }

    #[test]
    fn valid_custom_date_format_works() {
        let mut ctx = ctx();
        let (text, _) = expand_template("{{date: %Y-%m-%d}}", &mut ctx);
        // Формат ISO: 4 цифры-2 цифры-2 цифры
        let re_ok = text.len() == 10 && text.as_bytes()[4] == b'-' && text.as_bytes()[7] == b'-';
        assert!(re_ok, "ожидался ISO-формат даты, получено: {}", text);
    }

    #[test]
    fn cursor_marker_returns_tail_length() {
        let mut ctx = ctx();
        let (text, cursor) = expand_template("Привет, {{cursor}}мир!", &mut ctx);
        assert_eq!(text, "Привет, мир!");
        assert_eq!(cursor, Some(4)); // "мир!" = 4 символа после позиции курсора
    }

    #[test]
    fn cursor_marker_none_when_absent() {
        let mut ctx = ctx();
        let (_, cursor) = expand_template("простой текст", &mut ctx);
        assert_eq!(cursor, None);
    }

    #[test]
    fn multiple_tokens_in_one_text() {
        let mut values = HashMap::new();
        values.insert("Имя".to_string(), "Пётр".to_string());
        let mut ctx = ctx_with(values, "Х");
        let (text, _) = expand_template("{{ask:Имя}}, сегодня {{date}}. Цитата: {{clipboard}}", &mut ctx);
        assert!(text.starts_with("Пётр, сегодня "));
        assert!(text.ends_with(". Цитата: Х"));
        assert!(!text.contains("{{"));
    }

    // --- новые встроенные токены (PLAN.md 4.2) ---

    #[test]
    fn expand_datetime_token() {
        let mut ctx = ctx();
        let (text, _) = expand_template("[{{datetime}}]", &mut ctx);
        // дд.мм.гггг чч:мм = 16 символов + скобки
        assert_eq!(text.len(), 18, "ожидался формат «дд.мм.гггг чч:мм», получено: {}", text);
        assert!(!text.contains("{{"));
    }

    #[test]
    fn expand_weekday_token_is_russian() {
        let mut ctx = ctx();
        let (text, _) = expand_template("{{weekday}}", &mut ctx);
        const DAYS: [&str; 7] = [
            "понедельник", "вторник", "среда", "четверг",
            "пятница", "суббота", "воскресенье",
        ];
        assert!(DAYS.contains(&text.as_str()), "ожидался день недели, получено: {}", text);
    }

    #[test]
    fn date_offset_days_and_weeks() {
        let mut ctx = ctx();
        // Формат дд.мм.гггг = 10 символов; точная дата «завтра» зависит от
        // момента запуска, поэтому проверяем формат и отличие от {{date}}
        let (plus7, _) = expand_template("{{date+7d}}", &mut ctx);
        let (minus2w, _) = expand_template("{{date-2w}}", &mut ctx);
        let (today, _) = expand_template("{{date}}", &mut ctx);
        for t in [&plus7, &minus2w] {
            assert_eq!(t.chars().count(), 10, "ожидался формат дд.мм.гггг: {}", t);
        }
        assert_ne!(plus7, today);
        assert_ne!(minus2w, today);
    }

    #[test]
    fn date_offset_invalid_specs_do_not_panic() {
        let mut ctx = ctx();
        // Все невалидные варианты — безопасная заглушка (как format_datetime)
        for spec in ["{{date+xd}}", "{{date-}}", "{{date+7}}", "{{date+7д}}", "{{date+99999999999d}}"] {
            let (text, _) = expand_template(spec, &mut ctx);
            assert!(text.contains("неверный формат"), "{} -> {}", spec, text);
        }
    }

    #[test]
    fn counter_increments_per_call_and_per_name() {
        // Реальный режим: номера бронируются заранее (reserve_counters),
        // expand_half забирает их из очереди по порядку вхождений токенов
        let mut counters: HashMap<String, u64> = HashMap::new();
        let reserved = reserve_counters(
            "{{counter}} {{counter}} {{counter:Счёт}} {{counter:Счёт}}",
            &HashMap::new(),
            &mut counters,
        );
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), HashMap::new(), reserved);
        let (text, _) = expand_template(
            "{{counter}} {{counter}} {{counter:Счёт}} {{counter:Счёт}}",
            &mut ctx,
        );
        assert_eq!(text, "1 2 1 2");
        // Счётчик по умолчанию и именованный — независимые последовательности
        assert_eq!(counters.get("").copied(), Some(2));
        assert_eq!(counters.get("Счёт").copied(), Some(2));
    }

    #[test]
    fn counter_inside_user_var_reserved() {
        // {{counter}} внутри значения переменной тоже бронируется (глубина 1)
        let mut vars = HashMap::new();
        vars.insert("номер".to_string(), "№{{counter}}".to_string());
        let mut counters: HashMap<String, u64> = HashMap::new();
        let reserved = reserve_counters("Заказ {{номер}}", &vars, &mut counters);
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), vars, reserved);
        let (text, _) = expand_template("Заказ {{номер}}", &mut ctx);
        assert_eq!(text, "Заказ №1");
        assert_eq!(counters.get("").copied(), Some(1));
    }

    #[test]
    fn reserve_counters_parallel_calls_give_distinct_numbers() {
        // Review F2: две «параллельные» брони на общем counters-map
        // не должны выдать одинаковый номер
        let mut counters: HashMap<String, u64> = HashMap::new();
        let r1 = reserve_counters("{{counter:Счёт}}", &HashMap::new(), &mut counters);
        let r2 = reserve_counters("{{counter:Счёт}}", &HashMap::new(), &mut counters);
        assert_eq!(r1.get("Счёт").and_then(|q| q.front()).copied(), Some(1));
        assert_eq!(r2.get("Счёт").and_then(|q| q.front()).copied(), Some(2));
    }

    #[test]
    fn counter_preview_does_not_increment() {
        let counters: HashMap<String, u64> = HashMap::new();
        let mut ctx = ExpandCtx::preview(HashMap::new(), String::new(), HashMap::new(), counters);
        let (a, _) = expand_template("{{counter}}", &mut ctx);
        let (b, _) = expand_template("{{counter}}", &mut ctx);
        // Предпросмотр показывает «следующее» значение и не меняет состояние
        assert_eq!(a, "1");
        assert_eq!(b, "1");
        assert_eq!(ctx.counters.get("").copied(), None);
    }

    #[test]
    fn counter_without_reservation_keeps_token() {
        // Реальный режим, но бронь пуста (токен не покрыт) — номер не выдумывается
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), HashMap::new(), HashMap::new());
        let (text, _) = expand_template("[{{counter}}]", &mut ctx);
        assert_eq!(text, "[{{counter}}]");
    }

    #[test]
    fn random_digits_respects_length() {
        let mut ctx = ctx();
        let (text, _) = expand_template("{{random:6}}", &mut ctx);
        assert_eq!(text.chars().count(), 6);
        assert!(text.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn random_digits_invalid_n_keeps_placeholder() {
        let mut ctx = ctx();
        for spec in ["{{random:0}}", "{{random:99}}", "{{random:abc}}", "{{random:-3}}"] {
            let (text, _) = expand_template(spec, &mut ctx);
            assert!(text.contains("неверный формат"), "{} -> {}", spec, text);
        }
    }

    #[test]
    fn uuid_token_format() {
        let mut ctx = ctx();
        let (text, _) = expand_template("{{uuid}}", &mut ctx);
        // 8-4-4-4-12 hex, версия 4, вариант 8/9/a/b
        let bytes: Vec<&str> = text.split('-').collect();
        assert_eq!(bytes.len(), 5);
        assert!(bytes.iter().zip([8, 4, 4, 4, 12]).all(|(p, n)| p.len() == n));
        assert!(text.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        assert_eq!(bytes[2].chars().next(), Some('4'));
        assert!(matches!(bytes[3].chars().next(), Some('8') | Some('9') | Some('a') | Some('b')));
    }

    // --- токены второй очереди (PLAN.md 4.2) ---

    #[test]
    fn expand_year_month_day_tokens() {
        let now = Local::now();
        let mut ctx = ctx();
        let (y, _) = expand_template("{{year}}", &mut ctx);
        let (m, _) = expand_template("{{month}}", &mut ctx);
        let (d, _) = expand_template("{{day}}", &mut ctx);
        assert_eq!(y, now.format("%Y").to_string());
        assert_eq!(m, now.format("%m").to_string());
        assert_eq!(d, now.format("%d").to_string());
        assert_eq!(y.len(), 4);
        assert_eq!(m.len(), 2);
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn expand_timestamp_token_is_unix_seconds() {
        let before = Local::now().timestamp();
        let mut ctx = ctx();
        let (text, _) = expand_template("{{timestamp}}", &mut ctx);
        let after = Local::now().timestamp();
        let ts: i64 = text.parse().expect("timestamp — целое число секунд");
        assert!((before..=after).contains(&ts), "{} не в [{}, {}]", ts, before, after);
    }

    #[test]
    fn expand_newline_token() {
        let mut ctx = ctx();
        let (text, _) = expand_template("первая{{newline}}вторая", &mut ctx);
        assert_eq!(text, "первая\nвторая");
    }

    #[test]
    fn expand_user_token_from_env() {
        // Тест не зависит от фактического имени пользователя в системе:
        // проверяем, что токен берёт значение из USERNAME/USER, если оно есть
        let expected = env_var_first(&["USERNAME", "USER"]);
        let mut ctx = ctx();
        let (text, _) = expand_template("{{user}}", &mut ctx);
        assert_eq!(text, expected);
    }

    #[test]
    fn expand_env_token() {
        // Безопасно в тесте: ставим свою переменную с уникальным именем
        // (тесты потока одного процесса, но имя достаточно уникальное)
        std::env::set_var("SMART_TYPER_TEST_VAR", "значение42");
        let mut ctx = ctx();
        let (text, _) = expand_template("{{env:SMART_TYPER_TEST_VAR}}", &mut ctx);
        assert_eq!(text, "значение42");
        let (missing, _) = expand_template("[{{env:НЕТ_ТАКОЙ_ПЕРЕМЕННОЙ_XYZ}}]", &mut ctx);
        assert_eq!(missing, "[]"); // несуществующая — пустая строка, не паника
        std::env::remove_var("SMART_TYPER_TEST_VAR");
    }

    #[test]
    fn second_queue_tokens_priority_over_user_vars() {
        // Новые встроенные имена перекрывают пользовательские переменные
        // (матчатся раньше в expand_half) и запрещены is_builtin_token_name
        let mut vars = HashMap::new();
        vars.insert("year".to_string(), "ПОДМЕНА".to_string());
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), vars, HashMap::new());
        let (text, _) = expand_template("{{year}}", &mut ctx);
        assert_ne!(text, "ПОДМЕНА");
        assert_eq!(text, Local::now().format("%Y").to_string());
    }

    #[test]
    fn is_builtin_token_name_covers_second_queue() {
        for n in ["year", "month", "day", "timestamp", "newline", "user", "env:ИМЯ", "YEAR", " Day "] {
            assert!(is_builtin_token_name(n), "{} должен считаться встроенным", n);
        }
        assert!(!is_builtin_token_name("моя_переменная"));
        assert!(!is_builtin_token_name("environment")); // не путать с env:
    }

    // --- пользовательские переменные (PLAN.md 4.2) ---

    #[test]
    fn user_var_substituted() {
        let mut vars = HashMap::new();
        vars.insert("подпись".to_string(), "С уважением, Иван".to_string());
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), vars, HashMap::new());
        let (text, _) = expand_template("Письмо: {{подпись}}", &mut ctx);
        assert_eq!(text, "Письмо: С уважением, Иван");
    }

    #[test]
    fn user_var_value_expands_builtin_tokens_depth_one() {
        let mut vars = HashMap::new();
        vars.insert("сегодня".to_string(), "Дата: {{date}}".to_string());
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), vars, HashMap::new());
        let (text, _) = expand_template("{{сегодня}}", &mut ctx);
        assert!(text.starts_with("Дата: "));
        assert!(!text.contains("{{"));
    }

    #[test]
    fn user_var_cannot_reference_another_var() {
        // Глубина подстановки ограничена 1: переменная, ссылающаяся на другую
        // переменную, оставляет её токен как есть (защита от циклов)
        let mut vars = HashMap::new();
        vars.insert("a".to_string(), "значение-A".to_string());
        vars.insert("b".to_string(), "ссылка: {{a}}".to_string());
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), vars, HashMap::new());
        let (text, _) = expand_template("{{b}}", &mut ctx);
        assert_eq!(text, "ссылка: {{a}}");
    }

    #[test]
    fn self_referencing_var_does_not_loop() {
        let mut vars = HashMap::new();
        vars.insert("x".to_string(), "[{{x}}]".to_string());
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), vars, HashMap::new());
        let (text, _) = expand_template("{{x}}", &mut ctx);
        // Внутренний токен не раскрывается (allow_vars=false на глубине 1)
        assert_eq!(text, "[{{x}}]");
    }

    #[test]
    fn disabled_or_unknown_var_kept_as_is() {
        let mut ctx = ctx();
        let (text, _) = expand_template("{{нет_такой}}", &mut ctx);
        assert_eq!(text, "{{нет_такой}}");
    }

    #[test]
    fn builtin_tokens_take_priority_over_user_var() {
        // Пользовательская переменная с именем встроенного токена не должна
        // его перекрывать: «date» матчится в arm'е встроенных токенов раньше
        let mut vars = HashMap::new();
        vars.insert("date".to_string(), "ПОДМЕНА".to_string());
        let mut ctx = ExpandCtx::new(HashMap::new(), String::new(), vars, HashMap::new());
        let (text, _) = expand_template("{{date}}", &mut ctx);
        assert_ne!(text, "ПОДМЕНА");
        assert!(!text.contains("{{"));
    }

    #[test]
    fn vars_map_filters_disabled_and_empty_names() {
        let list = vec![
            UserVar { id: "1".into(), name: "рабочая".into(), value: "v".into(), enabled: true },
            UserVar { id: "2".into(), name: "выключена".into(), value: "v".into(), enabled: false },
            UserVar { id: "3".into(), name: "  ".into(), value: "v".into(), enabled: true },
            UserVar { id: "4".into(), name: " с пробелами ".into(), value: "v".into(), enabled: true },
        ];
        let m = vars_map(&list);
        assert!(m.contains_key("рабочая"));
        assert!(!m.contains_key("выключена"));
        assert!(!m.contains_key("  "));
        assert!(m.contains_key("с пробелами"), "имя должно тримиться");
    }

    #[test]
    fn builtin_token_names_rejected() {
        // Точные имена и префиксные токены (регистронезависимо, с пробелами)
        for name in ["date", "Date", " uuid ", "counter", "weekday"] {
            assert!(is_builtin_token_name(name), "{} должен отклоняться", name);
        }
        for name in ["date: %Y", "counter:Счёт", "ask:Имя", "random:4", "date+7d", "date-2w"] {
            assert!(is_builtin_token_name(name), "{} должен отклоняться", name);
        }
        // Обычные имена проходят
        for name in ["подпись", "дата", "my_date", "counter1", "e-mail"] {
            assert!(!is_builtin_token_name(name), "{} не должен отклоняться", name);
        }
    }

    // --- сериализация: обратная совместимость (PLAN.md 4.1) ---

    #[test]
    fn old_shortcut_json_without_folder_id_loads() {
        // Старый shortcuts.json без folderId должен читаться как раньше
        let json = r#"{
            "id": "1", "trigger": "ok", "description": "",
            "contents": ["хорошо"], "activation": ";",
            "delay": 250, "addSpace": false, "matchCase": false,
            "useEverywhere": true, "isDeleted": false
        }"#;
        let r: ShortcutRule = serde_json::from_str(json).expect("старый JSON должен парситься");
        assert_eq!(r.folder_id, None);
    }

    #[test]
    fn folder_id_survives_roundtrip() {
        let json = r#"{
            "id": "1", "trigger": "ok", "description": "",
            "contents": ["хорошо"], "activation": ";", "folderId": "f-1"
        }"#;
        let r: ShortcutRule = serde_json::from_str(json).unwrap();
        assert_eq!(r.folder_id.as_deref(), Some("f-1"));
        let back: serde_json::Value = serde_json::to_value(&r).unwrap();
        assert_eq!(back["folderId"], "f-1");
    }

    // --- извлечение ask-меток ---

    #[test]
    fn extract_ask_labels_dedupes() {
        let labels = extract_ask_labels("{{ask:Имя}} и снова {{ask:Имя}} и {{ask:Дата}}");
        assert_eq!(labels, vec!["Имя".to_string(), "Дата".to_string()]);
    }

    #[test]
    fn extract_ask_labels_empty() {
        assert!(extract_ask_labels("обычный текст {{date}}").is_empty());
    }

    #[test]
    fn ask_rule_detected_in_content() {
        let mut r = rule("meet", "none", false);
        r.contents = vec!["Привет, {{ask:Имя}}!".to_string()];
        let labels: Vec<String> = r.contents.iter()
            .flat_map(|c| extract_ask_labels(c))
            .collect();
        assert_eq!(labels, vec!["Имя".to_string()]);
    }

    #[test]
    fn extract_ask_labels_finds_spaced_token() {
        // F3: «{{ ask:Имя }}» с пробелами теперь находится (общий trim токена)
        assert_eq!(
            extract_ask_labels("Привет, {{ ask:Имя }}!"),
            vec!["Имя".to_string()]
        );
    }

    // --- collect_ask_labels: метки из значений переменных (review F6) ---

    #[test]
    fn collect_ask_labels_direct_and_from_vars() {
        let mut r = rule("meet", "none", false);
        r.contents = vec!["{{ask:Имя}}, {{greeting}}".to_string()];
        let mut vars = HashMap::new();
        vars.insert("greeting".to_string(), "Добрый день, {{ask:Должность}}!".to_string());
        // Прямая метка + метка из значения использованной переменной
        assert_eq!(
            collect_ask_labels(&r, &vars),
            vec!["Имя".to_string(), "Должность".to_string()]
        );
    }

    #[test]
    fn collect_ask_labels_ignores_unreferenced_var() {
        let mut r = rule("meet", "none", false);
        r.contents = vec!["простой текст".to_string()];
        let mut vars = HashMap::new();
        vars.insert("greeting".to_string(), "{{ask:Лишнее}}".to_string());
        // Переменная не упоминается в тексте — её метки не запрашиваем
        assert!(collect_ask_labels(&r, &vars).is_empty());
    }

    #[test]
    fn collect_ask_labels_var_reference_with_spaces() {
        // F6-residual: ссылка «{{ greeting }}» с пробелами распознаётся
        let mut r = rule("meet", "none", false);
        r.contents = vec!["Привет, {{ greeting }}!".to_string()];
        let mut vars = HashMap::new();
        vars.insert("greeting".to_string(), "{{ask:Имя}}".to_string());
        assert_eq!(collect_ask_labels(&r, &vars), vec!["Имя".to_string()]);
    }

    #[test]
    fn collect_ask_labels_dedupes() {
        let mut r = rule("meet", "none", false);
        r.contents = vec!["{{ask:Имя}} и {{greeting}}".to_string()];
        let mut vars = HashMap::new();
        vars.insert("greeting".to_string(), "{{ask:Имя}}".to_string());
        assert_eq!(collect_ask_labels(&r, &vars), vec!["Имя".to_string()]);
    }

    #[test]
    fn references_var_exact_token_only() {
        assert!(references_var("{{greeting}}", "greeting"));
        assert!(references_var("{{ greeting }}", "greeting"));
        // Подстрока имени или текст без токена — не ссылка
        assert!(!references_var("{{greetings}}", "greeting"));
        assert!(!references_var("greeting", "greeting"));
        // Функция чисто текстовая: отличить встроенный токен от имени
        // переменной — задача expand_half (встроенные матчатся раньше)
        assert!(references_var("{{date}}", "date"));
    }

    // --- экспорт/импорт (merge_import) ---

    fn folder(id: &str, name: &str) -> Folder {
        Folder { id: id.to_string(), name: name.to_string() }
    }

    fn rule_in_folder(id: &str, trigger: &str, folder_id: Option<&str>) -> ShortcutRule {
        let mut r = rule(trigger, ";", false);
        r.id = id.to_string();
        r.folder_id = folder_id.map(|f| f.to_string());
        r
    }

    #[test]
    fn import_adds_new_folders_and_rules() {
        let mut folders = vec![];
        let mut rules = vec![];
        let report = merge_import(
            &mut folders,
            &mut rules,
            vec![folder("f-1", "Работа")],
            vec![rule_in_folder("r-1", "спс", Some("f-1"))],
        );
        assert_eq!(report, ImportReport { folders_added: 1, rules_added: 1, rules_skipped: 0 });
        assert_eq!(folders.len(), 1);
        assert_eq!(rules[0].folder_id.as_deref(), Some("f-1")); // id сохранён (не занят)
    }

    #[test]
    fn import_matches_folder_by_name_and_relinks_rule() {
        // Папка с таким именем уже есть (другой id) — правило перепривязывается
        let mut folders = vec![folder("local-1", "Работа")];
        let mut rules = vec![];
        let report = merge_import(
            &mut folders,
            &mut rules,
            vec![folder("import-1", "работа")], // регистронезависимо
            vec![rule_in_folder("r-1", "спс", Some("import-1"))],
        );
        assert_eq!(report.folders_added, 0); // дубль не создан
        assert_eq!(folders.len(), 1);
        assert_eq!(rules[0].folder_id.as_deref(), Some("local-1"));
    }

    #[test]
    fn reimport_same_file_duplicates_nothing() {
        let mut folders = vec![];
        let mut rules = vec![];
        let mut import = || {
            merge_import(
                &mut folders,
                &mut rules,
                vec![folder("f-1", "Работа")],
                vec![rule_in_folder("r-1", "спс", Some("f-1"))],
            )
        };
        let first = import();
        let second = import();
        assert_eq!(first, ImportReport { folders_added: 1, rules_added: 1, rules_skipped: 0 });
        assert_eq!(second, ImportReport { folders_added: 0, rules_added: 0, rules_skipped: 1 });
        assert_eq!(rules.len(), 1);
        assert_eq!(folders.len(), 1);
    }

    #[test]
    fn import_rule_with_unknown_folder_goes_to_none() {
        // folderId без соответствия в импорте — обнуляем («Без папки»),
        // «висячие» ссылки не создаём
        let mut folders = vec![];
        let mut rules = vec![];
        merge_import(
            &mut folders,
            &mut rules,
            vec![],
            vec![rule_in_folder("r-1", "спс", Some("f-ghost"))],
        );
        assert_eq!(rules[0].folder_id, None);
    }

    #[test]
    fn import_folder_id_conflict_gets_new_id() {
        // Локальная папка заняла id из файла, но с другим именем:
        // для импортируемой генерируется новый id, правило перепривязано
        let mut folders = vec![folder("f-1", "Локальная")];
        let mut rules = vec![];
        merge_import(
            &mut folders,
            &mut rules,
            vec![folder("f-1", "Импортированная")],
            vec![rule_in_folder("r-1", "спс", Some("f-1"))],
        );
        assert_eq!(folders.len(), 2);
        let imported = &folders[1];
        assert_eq!(imported.name, "Импортированная");
        assert_ne!(imported.id, "f-1");
        assert_eq!(rules[0].folder_id.as_deref(), Some(imported.id.as_str()));
    }

    #[test]
    fn import_clears_deleted_flag_and_trims_long_names() {
        let mut folders = vec![];
        let mut rules = vec![];
        let mut trashed = rule_in_folder("r-1", "спс", None);
        trashed.is_deleted = true;
        let long_name = "ы".repeat(300);
        merge_import(
            &mut folders,
            &mut rules,
            vec![folder("f-1", &long_name)],
            vec![trashed],
        );
        assert!(!rules[0].is_deleted);
        assert_eq!(folders[0].name.chars().count(), 200);
    }

    #[test]
    fn export_data_roundtrip_json() {
        let data = ExportData {
            app: "Shustropis".to_string(),
            version: 1,
            exported_at: "2026-09-28T12:00:00+03:00".to_string(),
            folders: vec![folder("f-1", "Работа")],
            rules: vec![rule_in_folder("r-1", "спс", Some("f-1"))],
        };
        let json = serde_json::to_string_pretty(&data).unwrap();
        let back: ExportData = serde_json::from_str(&json).unwrap();
        assert_eq!(back.folders[0].id, "f-1");
        assert_eq!(back.rules[0].folder_id.as_deref(), Some("f-1"));
        // camelCase в файле — как ожидает fallback-парсер и человек
        assert!(json.contains("\"folderId\""));
        assert!(json.contains("\"exportedAt\""));
    }

    #[test]
    fn import_accepts_bare_rules_array() {
        // Файл без обёртки — голый массив правил (старые/ручные экспорты)
        let rules_json = serde_json::to_string(&vec![rule_in_folder("r-1", "спс", None)]).unwrap();
        let parsed: Result<Vec<ShortcutRule>, _> = serde_json::from_str(&rules_json);
        assert!(parsed.is_ok());
        assert_eq!(parsed.unwrap().len(), 1);
        // ExportData такой файл НЕ парсит (нет поля rules на верхнем уровне) —
        // поэтому fallback в import_data проверяет массив вторым
        assert!(serde_json::from_str::<ExportData>(&rules_json).is_err());
    }

    // --- скользящее окно буфера ---

    #[test]
    fn long_trigger_matches_within_buffer_limit() {
        // Триггер из 100 символов (UI-максимум) должен срабатывать: лимит буфера 128
        let long = "a".repeat(100);
        let rules = vec![rule(&long, "none", false)];
        let buffer = format!("prefix{}", long);
        assert!(find_match(&rules, &buffer).is_some());
        assert!(BUFFER_LIMIT_CHARS > 100);
    }
}

#[test]
fn generation_and_pause_cancel_stale_automatic_input() {
    let dest = Destination {
        copy_only: false,
        target: None,
        generation: 7,
    };
    assert!(!dest.allowed(8, false, true));
    assert!(!dest.allowed(7, true, true));
    assert!(dest.allowed(7, true, false));
    assert!(!dest.allowed(8, false, false));
    assert!(!dest.matches());
}

#[test]
fn manual_rule_does_not_shadow_an_automatic_one(){
    let mut rules:Vec<ShortcutRule>=serde_json::from_value(serde_json::json!([
        {"id":"a","trigger":"x","description":"","activation":"!","contents":["a"],"useEverywhere":false},
        {"id":"b","trigger":"x","description":"","activation":"!","contents":["b"]}
    ])).unwrap();
    assert_eq!(find_match(&rules,"!x").unwrap().0.id,"b");
    rules.pop();
    assert!(find_match(&rules,"!x").is_none());
}
