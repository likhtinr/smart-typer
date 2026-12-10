use super::*;
#[path="transfer.rs"]
pub mod transfer;
use storage::{encode, Disk, Library, COUNTERS, FOLDERS, RULES, STATS, VARS};
pub type Gate = Mutex<Disk>;
type Res<T> = Result<T, String>;
fn lock<T>(m: &Mutex<T>) -> Res<std::sync::MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| "Хранилище недоступно. Перезапустите приложение.".into())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    first_run: bool,
    library: Library,
    notices: Vec<String>,
}
fn view(d: &Disk, s: &AppStateData) -> View {
    View {
        first_run: d.first_run,
        library: Library {
            rules: s.rules.clone(),
            folders: s.folders.clone(),
            variables: s.raw_vars.clone(),
        },
        notices: d.notices.clone(),
    }
}
#[tauri::command]
pub fn open_storage(app: AppHandle) -> Res<View> {
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    let state = app.state::<AppState>();
    if !d.ready {
        let loaded = d.open()?;
        let mut s = lock(&state)?;
        s.rules = loaded.library.rules;
        s.folders = loaded.library.folders;
        s.raw_vars = loaded.library.variables;
        s.vars = vars_map(&s.raw_vars);
        s.stats = loaded.stats;
        s.counters = loaded.counters;
    }
    let s = lock(&state)?;
    Ok(view(&d, &s))
}
#[cfg(test)]
pub(super) fn validate_rules(rules: &[ShortcutRule]) -> Res<()> {
    validate_changes(rules, &[])
}
// Grandfather unchanged legacy fields so they cannot block unrelated edits.
fn validate_changes(rules: &[ShortcutRule], previous: &[ShortcutRule]) -> Res<()> {
    images::check_total(rules)?;
    let old: HashMap<_, _> = previous.iter().map(|r| (&r.id, r)).collect();
    let mut ids = HashSet::new();
    for r in rules {
        if r.id.is_empty() || !ids.insert(&r.id) {
            return Err("Пустой или повторяющийся идентификатор сокращения".into());
        }
        let prior = old.get(&r.id);
        if r.delay > 3_600_000 && !prior.is_some_and(|p| p.delay == r.delay) {
            return Err("Задержка должна быть от 0 до 3600000 мс".into());
        }
        if r.trigger.chars().count() > 100 && !prior.is_some_and(|p| p.trigger == r.trigger) {
            return Err("Сокращение длиннее 100 символов".into());
        }
        if !matches!(r.activation.as_str(), ";" | "!" | "none" | "typo" | "")
            && !prior.is_some_and(|p| p.activation == r.activation)
        {
            return Err("Неизвестный метод активации".into());
        }
    }
    Ok(())
}
#[tauri::command]
pub fn save_rules(app: AppHandle, rules: Vec<ShortcutRule>, folders: Vec<Folder>) -> Res<()> {
    validate_folders(&folders)?;
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    validate_changes(&rules, &lock(&app.state::<AppState>())?.rules)?;
    d.commit(&[(RULES, encode(&rules)?), (FOLDERS, encode(&folders)?)])?;
    let state = app.state::<AppState>();
    let mut s = lock(&state)?;
    s.buffer.clear();
    s.generation = s.generation.wrapping_add(1);
    #[cfg(windows)]
    delivery::cancel_render();
    s.rules = rules;
    s.folders = folders;
    Ok(())
}
#[tauri::command]
pub fn sync_vars(app: AppHandle, vars: Vec<UserVar>) -> Res<()> {
    validate_vars(&vars)?;
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    d.commit(&[(VARS, encode(&vars)?)])?;
    let state = app.state::<AppState>();
    let mut s = lock(&state)?;
    s.vars = vars_map(&vars);
    s.buffer.clear();
    s.generation = s.generation.wrapping_add(1);
    #[cfg(windows)]
    delivery::cancel_render();
    s.raw_vars = vars;
    Ok(())
}
pub fn reserve(
    app: &AppHandle,
    text: &str,
) -> Res<(HashMap<String, String>, HashMap<String, VecDeque<u64>>)> {
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    d.writable()?;
    let state = app.state::<AppState>();
    let (vars, mut counters) = {
        let s = lock(&state)?;
        if !privacy::access(text,&s.vars).allowed(s.privacy.options){return Err(privacy::BLOCKED.into())}
        (s.vars.clone(), s.counters.clone())
    };
    let mut names = vec![];
    collect_counter_names(text, &vars, true, &mut names);
    for name in &names {
        if counters.get(name).copied().unwrap_or(0) > u64::MAX - names.len() as u64 {
            return Err("Переполнение счётчика".into());
        }
    }
    let reserved = reserve_counters(text, &vars, &mut counters);
    if !reserved.is_empty() {
        d.commit(&[(COUNTERS, encode(&counters)?)])?;
        lock(&state)?.counters = counters;
    }
    Ok((vars, reserved))
}
fn flush_stats(d: &mut Disk, state: &AppState) -> Res<()> {
    if d.stats_dirty {
        let stats = lock(state)?.stats.clone();
        d.commit(&[(STATS, encode(&stats)?)])?;
        d.stats_dirty = false;
    }
    Ok(())
}
pub fn record(app: &AppHandle, rule: &ShortcutRule, chars: u64) -> Res<()> {
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    let state = app.state::<AppState>();
    {
        let mut s = lock(&state)?;
        if !s.privacy.options.stats {return Ok(())}
        let e = s.stats.per_rule.entry(rule.id.clone()).or_default();
        e.count = e.count.saturating_add(1);
        e.chars = e.chars.saturating_add(chars);
        e.trigger = rule.trigger.clone();
        e.description = rule.description.clone();
    }
    d.stats_dirty = true;
    flush_stats(&mut d, &state)
}
#[tauri::command]
pub fn reset_stats(app: AppHandle) -> Res<()> {
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    let stats = UsageStats::default();
    d.commit(&[(STATS, encode(&stats)?)])?;
    lock(&app.state::<AppState>())?.stats = stats;
    d.stats_dirty = false;
    Ok(())
}
#[tauri::command]
pub fn retry_storage(app: AppHandle) -> Res<()> {
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    d.writable()?;
    flush_stats(&mut d, &app.state::<AppState>())
}
pub struct Insertion(AppHandle);
impl Insertion {
    pub fn start(app: &AppHandle) -> Option<Self> {
        let gate = app.state::<Gate>();
        let mut d = gate.lock().ok()?;
        d.writable().ok()?;
        d.active += 1;
        Some(Self(app.clone()))
    }
}
impl Drop for Insertion {
    fn drop(&mut self) {
        if let Ok(mut d) = self.0.state::<Gate>().lock() {
            d.active -= 1;
        }
    }
}
pub fn prepare_exit(d: &mut Disk, state: &AppState, discard: bool) -> Res<()> {
    if d.active != 0 {
        return Err("Завершается вставка. Повторите выход через секунду.".into());
    }
    #[cfg(windows)]
    if delivery::has_backup() {
        return Err(delivery::PENDING.into());
    }
    if !discard {
        flush_stats(d, state)?;
    }
    d.closing = true;
    Ok(())
}
#[tauri::command]
pub fn finish_exit(app: AppHandle, discard: bool) -> Res<()> {
    {
        let gate = app.state::<Gate>();
        let mut d = lock(&gate)?;
        prepare_exit(&mut d, &app.state::<AppState>(), discard)?;
    }
    app.exit(0);
    Ok(())
}

#[test]
fn unchanged_legacy_delay_does_not_block_another_rule() {
    let mut rules:Vec<ShortcutRule>=serde_json::from_str(r#"[{"id":"a","trigger":"x","description":"","contents":[],"activation":"!","delay":3600001},{"id":"b","trigger":"y","description":"","contents":[],"activation":"!"}]"#).unwrap();
    let original = rules.clone();
    rules[1].description = "edited".into();
    validate_changes(&rules, &original).unwrap();
    rules[0].delay += 1;
    assert!(validate_changes(&rules, &original).is_err());
}
