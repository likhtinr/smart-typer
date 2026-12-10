use super::*;
use std::path::Path;
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    pub clipboard: bool,
    pub environment: bool,
    pub stats: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            clipboard: true,
            environment: false,
            stats: true,
        }
    }
}
pub struct Settings {
    pub options: Options,
    error: String,
}
impl Settings {
    pub fn load(root: &Path) -> Self {
        let result = match fs::read(root.join("privacy.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Options::default()),
            Err(e) => Err(e.to_string()),
        };
        match result {
            Ok(options) => Self {
                options,
                error: String::new(),
            },
            Err(error) => Self {
                options: Options {
                    clipboard: false,
                    environment: false,
                    stats: false,
                },
                error,
            },
        }
    }
}
#[derive(Default, Clone, Copy, Serialize, Debug)]
pub struct Access {
    pub clipboard: bool,
    pub environment: bool,
}
impl Access {
    pub fn any(self) -> bool {
        self.clipboard || self.environment
    }
    pub fn merge(&mut self, other: Self) {
        self.clipboard |= other.clipboard;
        self.environment |= other.environment
    }
    pub fn allowed(self, p: Options) -> bool {
        (!self.clipboard || p.clipboard) && (!self.environment || p.environment)
    }
}
// Follow the same cursor split and single variable expansion as expand_template.
// Inspection never resolves a token, reads the clipboard or queries the environment.
pub fn access(text: &str, vars: &HashMap<String, String>) -> Access {
    fn scan(mut rest: &str, vars: Option<&HashMap<String, String>>, out: &mut Access) {
        while let Some((_, tail)) = rest.split_once("{{") {
            let Some((token, next)) = tail.split_once("}}") else {
                break;
            };
            let token = token.trim();
            if token == "clipboard" {
                out.clipboard = true
            } else if token == "user" || token.starts_with("env:") {
                out.environment = true
            } else if let Some(value) = vars.and_then(|m| m.get(token)) {
                scan(value, None, out)
            }
            rest = next;
        }
    }
    let mut out = Access::default();
    if let Some((a, b)) = text.split_once("{{cursor}}") {
        scan(a, Some(vars), &mut out);
        scan(b, Some(vars), &mut out)
    } else {
        scan(text, Some(vars), &mut out)
    }
    out
}
pub const BLOCKED:&str="Шаблону запрещён доступ к буферу обмена или переменным системы. Проверьте раздел «Конфиденциальность и запуск».";
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    options: Options,
    error: String,
    startup: Option<bool>,
    startup_error: String,
    simulation: bool,
}
fn startup(app: &AppHandle, set: Option<bool>) -> Result<bool, String> {
    // A debug executable depends on Vite and must never register itself at login.
    if cfg!(debug_assertions) {
        let path = app
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("startup-simulation.json");
        if let Some(enabled) = set {
            storage::atomic(&path, storage::encode(&enabled)?.as_bytes())?
        }
        return match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.to_string()),
        };
    }
    let manager = app.autolaunch();
    if let Some(enabled) = set {
        if enabled {
            manager.enable()
        } else {
            manager.disable()
        }
        .map_err(|e| e.to_string())?;
    }
    let actual = manager.is_enabled().map_err(|e| e.to_string())?;
    if set.is_some_and(|v| v != actual) {
        return Err("Windows не подтвердила изменение автозапуска.".into());
    }
    Ok(actual)
}
#[tauri::command]
pub fn privacy_status(app: AppHandle) -> Result<Status, String> {
    let result = startup(&app, None);
    let state = app.state::<AppState>();
    let s = state.lock().map_err(|_| "База недоступна")?;
    Ok(Status {
        options: s.privacy.options,
        error: s.privacy.error.clone(),
        startup: result.as_ref().ok().copied(),
        startup_error: result.err().unwrap_or_default(),
        simulation: cfg!(debug_assertions),
    })
}
#[tauri::command]
pub fn set_startup(app: AppHandle, enabled: bool) -> Result<bool, String> {
    startup(&app, Some(enabled))
}
#[tauri::command]
pub fn set_privacy(app: AppHandle, options: Options) -> Result<(), String> {
    let gate = app.state::<persistence::Gate>();
    let d = gate.lock().map_err(|_| "База недоступна")?;
    d.writable()?;
    if d.active != 0 {
        return Err("Дождитесь завершения вставки.".into());
    }
    let state = app.state::<AppState>();
    if !state
        .lock()
        .map_err(|_| "База недоступна")?
        .privacy
        .error
        .is_empty()
    {
        return Err("Проверьте privacy.json и перезапустите приложение.".into());
    }
    storage::atomic(
        &d.dir.join("privacy.json"),
        storage::encode(&options)?.as_bytes(),
    )?;
    let mut s = state.lock().map_err(|_| "База недоступна")?;
    s.privacy.options = options;
    s.generation = s.generation.wrapping_add(1);
    s.buffer.clear();
    s.last_input = None;
    #[cfg(windows)]
    delivery::cancel_render();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indirect_access_is_detected_without_expanding_values() {
        let vars = HashMap::from([("sig".into(), "{{ clipboard }} {{env:TEST}}".into())]);
        let a = access("{{cursor}}{{ sig }}", &vars);
        assert!(a.clipboard && a.environment);
        assert!(!a.allowed(Options::default()));
        assert!(access("{{ user }}", &vars).environment);
        assert!(!access("{{other}}", &vars).any());
        assert!(!access("{{clipboard}}", &vars).allowed(Options {
            clipboard: false,
            ..Default::default()
        }));
    }
    #[test]
    fn damaged_settings_fail_closed() {
        let root = std::env::temp_dir().join(random_uuid_v4());
        fs::create_dir(&root).unwrap();
        let p = root.join("privacy.json");
        fs::write(&p, b"{").unwrap();
        let s = Settings::load(&root);
        assert!(
            !s.error.is_empty()
                && !s.options.stats
                && !s.options.environment
                && !s.options.clipboard
        );
        fs::remove_file(p).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
