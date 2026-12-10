use super::*;
use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use rdev::simulate;
fn restore_foreground(_: isize) {}
fn simulate_paste() {
    #[cfg(target_os = "macos")]
    {
        let _ = simulate(&EventType::KeyPress(RdevKey::MetaLeft));
        let _ = simulate(&EventType::KeyPress(RdevKey::KeyV));
        thread::sleep(Duration::from_millis(50));
        let _ = simulate(&EventType::KeyRelease(RdevKey::KeyV));
        let _ = simulate(&EventType::KeyRelease(RdevKey::MetaLeft));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = simulate(&EventType::KeyPress(RdevKey::ControlLeft));
        let _ = simulate(&EventType::KeyPress(RdevKey::KeyV));
        thread::sleep(Duration::from_millis(50));
        let _ = simulate(&EventType::KeyRelease(RdevKey::KeyV));
        let _ = simulate(&EventType::KeyRelease(RdevKey::ControlLeft));
    }
}

pub fn execute_replacement(
    app: &AppHandle,
    _state: &AppState,
    rule: &ShortcutRule,
    trigger_len: usize,
    values: &HashMap<String, String>,
    restore_hwnd: Option<isize>,
) {
    // Возвращаем фокус приложению, где пользователь печатал (после picker/ask окон)
    if let Some(h) = restore_hwnd {
        restore_foreground(h);
        thread::sleep(Duration::from_millis(120));
    }

    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        return;
    };

    let Ok(mut clipboard) = Clipboard::new() else {
        return;
    };
    let old_text = clipboard.get_text().unwrap_or_default();

    let selected = {
        let mut rng = rand::rng();
        // Пустые варианты не выбираем: иначе слово стирается, ничего не вставляя (review W1).
        // find_match гарантирует, что непустой вариант хотя бы один.
        rule.contents
            .iter()
            .filter(|c| !c.is_empty())
            .choose(&mut rng)
            .cloned()
            .unwrap_or_default()
    };

    let (vars, reserved) = match persistence::reserve(app, &selected) {
        Ok(v) => v,
        Err(e) => {
            let _ = app.emit_to("main", "storage-error", e);
            return;
        }
    };
    let mut ctx = ExpandCtx::new(values.clone(), old_text.clone(), vars, reserved);
    let (expanded, cursor_marker) = expand_template(&selected, &mut ctx);
    let final_text = if rule.add_space {
        format!("{} ", expanded)
    } else {
        expanded
    };
    // Если был {{cursor}} — считаем, сколько раз нажать Left (плюс хвостовой пробел)
    let cursor_left = match cursor_marker {
        Some(n) => n + if rule.add_space { 1 } else { 0 },
        None => 0,
    };
    let inserted_chars = final_text.chars().count() as u64;

    // A counter must be durable before the trigger can be removed.
    for _ in 0..trigger_len {
        let _ = enigo.key(Key::Backspace, Direction::Click);
        thread::sleep(Duration::from_millis(10));
    }
    if clipboard.set_text(final_text).is_err() {
        return;
    }
    thread::sleep(Duration::from_millis(150));

    simulate_paste();
    thread::sleep(Duration::from_millis(150));

    // 3. Ставим курсор на место {{cursor}}, если он был
    for _ in 0..cursor_left {
        let _ = enigo.key(Key::LeftArrow, Direction::Click);
        thread::sleep(Duration::from_millis(5));
    }

    // Восстанавливаем буфер обмена
    let _ = clipboard.set_text(old_text);

    if let Err(e) = persistence::record(app, rule, inserted_chars) {
        let _ = app.emit_to("main", "storage-error", e);
    }
}
