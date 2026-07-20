#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use tauri_plugin_autostart::ManagerExt;
use rand::seq::IndexedRandom;
use rdev::{listen, Event, EventType};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{TrayIconBuilder, TrayIconEvent, MouseButton, MouseButtonState},
    AppHandle, Emitter, Manager, WindowEvent,
};

fn default_delay() -> u64 { 250 }
fn default_true() -> bool { true }

#[derive(Debug, Deserialize, Serialize, Clone)]
struct ShortcutRule {
    id: String,
    trigger: String,
    description: String,
    contents: Vec<String>,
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
}

struct AppStateData {
    rules: Vec<ShortcutRule>,
    buffer: String,
    is_paused: bool,
    is_window_focused: bool,
}

type AppState = Arc<Mutex<AppStateData>>;

// --- ФУНКЦИИ ФАЙЛОВОЙ СИСТЕМЫ ---

fn get_data_path(app: &AppHandle) -> PathBuf {
    let mut path = app.path().app_data_dir().expect("Не удалось найти папку данных");
    fs::create_dir_all(&path).unwrap();
    path.push("shortcuts.json");
    path
}

#[tauri::command]
fn save_shortcuts(app: AppHandle, shortcuts: Vec<ShortcutRule>) {
    let path = get_data_path(&app);
    let json = serde_json::to_string_pretty(&shortcuts).unwrap();
    let _ = fs::write(path, json);
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn toggle_pause(app: AppHandle, state: tauri::State<AppState>) -> bool {
    let mut data = state.lock().unwrap();
    data.is_paused = !data.is_paused;
    let _ = app.emit("pause-status", data.is_paused);
    data.is_paused
}

#[tauri::command]
fn get_pause_status(state: tauri::State<AppState>) -> bool {
    state.lock().unwrap().is_paused
}

#[tauri::command]
fn load_shortcuts(app: AppHandle) -> Vec<ShortcutRule> {
    let path = get_data_path(&app);
    if !path.exists() { return vec![]; }
    let json = fs::read_to_string(path).unwrap_or_default();
    serde_json::from_str(&json).unwrap_or_default()
}

#[tauri::command]
fn sync_rules(app: AppHandle, rules: String, state: tauri::State<AppState>) {
    if let Ok(parsed_rules) = serde_json::from_str::<Vec<ShortcutRule>>(&rules) {
        let mut data = state.lock().unwrap();
        data.rules = parsed_rules.clone();
        save_shortcuts(app, parsed_rules);
    }
}

fn execute_replacement(rule: &ShortcutRule, actual_trigger_len: usize) {
    let mut enigo = Enigo::new(&Settings::default()).unwrap();

    // 1. Стираем триггер
    for _ in 0..actual_trigger_len {
        let _ = enigo.key(Key::Backspace, Direction::Click);
        thread::sleep(Duration::from_millis(10));
    }

    // 2. Вставляем текст из буфера
        if let Ok(mut clipboard) = Clipboard::new() {
            let old_text = clipboard.get_text().unwrap_or_default();
            let mut rng = rand::rng();

            // Берем случайную фразу как есть (без добавления пробела в строку)
            let selected_content = rule.contents.choose(&mut rng).cloned().unwrap_or_default();

            let _ = clipboard.set_text(selected_content);
            thread::sleep(Duration::from_millis(150));

            // Кроссплатформенная вставка (Cmd+V для Mac, Ctrl+V для Windows/Linux)
            #[cfg(target_os = "macos")]
            {
                let _ = enigo.key(Key::Meta, Direction::Press);
                let _ = enigo.key(Key::Unicode('v'), Direction::Click);
                let _ = enigo.key(Key::Meta, Direction::Release);
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = enigo.key(Key::Control, Direction::Press);
                let _ = enigo.key(Key::Unicode('v'), Direction::Click);
                let _ = enigo.key(Key::Control, Direction::Release);
            }

            thread::sleep(Duration::from_millis(150));
            let _ = clipboard.set_text(old_text); // Возвращаем старый буфер
        }

        // 3. ЛОГИКА ПРОБЕЛА: Эмулируем физическое нажатие клавиши Space
        if rule.add_space {
            // Даем системе микро-паузу, чтобы вставка точно завершилась
            thread::sleep(Duration::from_millis(50));
            let _ = enigo.key(Key::Space, Direction::Click);
        }
    }

fn callback(event: Event, state: &AppState) {
    if let EventType::KeyPress(key) = event.event_type {

        // Проверка на паузу
        {
            let data = state.lock().unwrap();
            if data.is_paused || data.is_window_focused {
                            return;
                        }
        }

        // Обработка Backspace
        if key == rdev::Key::Backspace {
            let mut data = state.lock().unwrap();
            data.buffer.pop();
            return;
        }

        if let Some(char_string) = event.name {
            let mut matched_rule: Option<(ShortcutRule, String)> = None;

            {
                let mut data = state.lock().unwrap();
                data.buffer.push_str(&char_string);

                if data.buffer.chars().count() > 20 {
                    let new_buffer: String = data.buffer.chars().skip(1).collect();
                    data.buffer = new_buffer;
                }

                for rule in &data.rules {
                    if rule.is_deleted { continue; }
                    let actual_trigger = match rule.activation.as_str() {
                        ";" => format!(";{}", rule.trigger),
                        "!" => format!("!{}", rule.trigger),
                        _ => rule.trigger.clone(),
                    };

                    // Логика проверки регистра
                    let is_match = if rule.match_case {
                        data.buffer.ends_with(&actual_trigger)
                    } else {
                        data.buffer.to_lowercase().ends_with(&actual_trigger.to_lowercase())
                    };

                    if is_match {
                        matched_rule = Some((rule.clone(), actual_trigger));
                        break;
                    }
                } // <-- Теперь цикл закрывается правильно
            } // <-- Отпускаем Mutex перед запуском нового потока

            if let Some((rule, actual_trigger)) = matched_rule {
                let state_clone = Arc::clone(state);
                let snapshot = { state_clone.lock().unwrap().buffer.clone() };

                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(rule.delay));
                    let mut data = state_clone.lock().unwrap();
                    if data.buffer == snapshot {
                        data.buffer.clear();
                        drop(data);
                        execute_replacement(&rule, actual_trigger.chars().count());
                    }
                });
            }
        }
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let _ = app.autolaunch().enable();
            let initial_rules = load_shortcuts(app.handle().clone());
            let state = AppStateData { rules: initial_rules, buffer: String::new(), is_paused: false, is_window_focused: false };
            app.manage(Arc::new(Mutex::new(state)));

            let quit_i = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
                        let show_i = MenuItem::with_id(app, "show", "Настройки", true, None::<&str>)?;
                        let pause_i = MenuItem::with_id(app, "pause_toggle", "Приостановить", true, None::<&str>)?;
                        let menu = Menu::with_items(app, &[&show_i, &pause_i, &quit_i])?;

                        // Прямая инициализация без проблемного .with_id() как метода
                        let tray = TrayIconBuilder::with_id("main_tray")
                            .menu(&menu)
                            .show_menu_on_left_click(false)
                            .tooltip("Шустропись")
                            .build(app)?;

                        if let Some(icon) = app.default_window_icon() {
                            tray.set_icon(Some(icon.clone()))?;
                        }

                        let pause_i_clone = pause_i.clone();

                        // Обработка событий меню
                        app.on_menu_event(move |app, event| {
                                        if event.id() == "pause_toggle" {
                                            let state_handle = app.state::<AppState>();
                                            let mut data = state_handle.lock().unwrap();
                                            data.is_paused = !data.is_paused;

                                            // 4. Меняем текст кнопки в трее в зависимости от статуса
                                            if data.is_paused {
                                                let _ = pause_i_clone.set_text("Возобновить");
                                            } else {
                                                let _ = pause_i_clone.set_text("Приостановить");
                                            }

                                            // ОТПРАВЛЯЕМ СОБЫТИЕ ВО ФРОНТЕНД
                                            let _ = app.emit("pause-status", data.is_paused);
                                        }
                                        if event.id() == "quit" {
                                            std::process::exit(0);
                                        }
                                        if event.id() == "show" {
                                            if let Some(w) = app.get_webview_window("main") {
                                                let _ = w.show();
                                                let _ = w.set_focus();
                                            }
                                        }
                                    });

                        app.on_tray_icon_event(|app, event| {
                                    // Если произошел клик левой кнопкой мыши и кнопку отпустили (Up)
                                    if let TrayIconEvent::Click {
                                        button: MouseButton::Left,
                                        button_state: MouseButtonState::Up,
                                        ..
                                    } = event {
                                        // Ищем окно и показываем его
                                        if let Some(window) = app.get_webview_window("main") {
                                            let _ = window.show();
                                            let _ = window.set_focus(); // Выводим поверх всех окон
                                        }
                                    }
                                });

            let state_mutex = app.state::<AppState>().inner().clone();
            thread::spawn(move || {
                let _ = listen(move |event| callback(event, &state_mutex));
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![sync_rules, load_shortcuts, save_shortcuts, hide_window, toggle_pause, get_pause_status])
        .on_window_event(|window, event| {
                    match event {
                        // Прячем в трей при нажатии на крестик
                        WindowEvent::CloseRequested { api, .. } => {
                            window.hide().unwrap();
                            api.prevent_close();
                        }
                        // Слушаем фокус окна
                        WindowEvent::Focused(focused) => {
                            if let Ok(mut data) = window.state::<AppState>().lock() {
                                data.is_window_focused = *focused;
                                data.buffer.clear(); // Сбрасываем память набранного текста при переключении окон
                            }
                        }
                        _ => {}
                    }
                })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}