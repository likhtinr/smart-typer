//! Input policy. No field values, window titles or executable paths are persisted.
use super::*;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc;

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    manual_only: bool,
    excluded: BTreeSet<String>,
}
fn name(raw: &str) -> Result<String, String> {
    let n = raw.trim().to_lowercase();
    if n.is_empty()
        || n.len() > 255
        || n.chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        || n == ".exe"
        || n.ends_with('.')
    {
        return Err("Укажите имя программы, например chrome.exe".into());
    }
    Ok(if n.ends_with(".exe") {
        n
    } else {
        format!("{n}.exe")
    })
}
fn normalize(list: BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    list.iter().map(|s| name(s)).collect()
}
fn read(path: &std::path::Path) -> Result<Policy, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let mut p: Policy =
                serde_json::from_slice(&bytes).map_err(|e| format!("{} — {e}", path.display()))?;
            p.excluded = normalize(p.excluded)?;
            Ok(p)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Policy::default()),
        Err(e) => Err(format!("{} — {e}", path.display())),
    }
}
pub struct File(pub Mutex<PathBuf>);
#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Field {
    Normal,
    Password,
    Unknown,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    policy: Policy,
    temporary: BTreeSet<String>,
    error: String,
    last_app: String,
    field: Field,
    listener: String,
    listener_error: String,
}
type Reply = mpsc::SyncSender<Option<(Target, String, Field)>>;
enum Probe {
    Refresh,
    Confirm(Reply),
}
pub struct Input {
    status: Status,
    observed: Option<Target>,
    checked: Instant,
    probe: Option<mpsc::SyncSender<Probe>>,
    focus_revision: u64,
}
impl Input {
    pub fn new(path: &std::path::Path) -> Self {
        let (policy, error) = match read(path) {
            Ok(p) => (p, String::new()),
            Err(e) => (
                Policy {
                    manual_only: true,
                    ..Default::default()
                },
                e,
            ),
        };
        Self {
            status: Status {
                policy,
                temporary: BTreeSet::new(),
                error,
                last_app: String::new(),
                field: Field::Unknown,
                listener: "waiting".into(),
                listener_error: String::new(),
            },
            observed: None,
            checked: Instant::now(),
            probe: None,
            focus_revision: 0,
        }
    }
    // A click or Tab can enter a browser password field without changing HWND.
    // Drop the previous permission immediately. UI Automation runs off the hook.
    #[cfg(windows)]
    pub fn focus_may_change(&mut self) {
        self.observed = None;
        self.focus_revision = self.focus_revision.wrapping_add(1);
        if let Some(tx) = &self.probe {
            let _ = tx.try_send(Probe::Refresh);
        }
    }
    pub fn key_seen(&mut self) {
        if self.status.listener == "waiting" {
            self.status.listener = "running".into()
        }
    }
    fn allowed(&self, app: &str, field: Field, automatic: bool) -> bool {
        if field != Field::Normal {
            return false;
        }
        !automatic
            || (self.status.error.is_empty()
                && !self.status.policy.manual_only
                && !app.is_empty()
                && !self.status.policy.excluded.contains(app)
                && !self.status.temporary.contains(app))
    }
    pub fn track(&self, target: Option<Target>) -> bool {
        if self.status.policy.manual_only || !self.status.error.is_empty() {
            return false;
        }
        #[cfg(windows)]
        {
            let Some(t) = target else { return false };
            if native_password(t) {
                return false;
            }
            self.observed == Some(t)
                && self.checked.elapsed() < Duration::from_secs(2)
                && self.allowed(&self.status.last_app, self.status.field, true)
        }
        #[cfg(not(windows))]
        {
            let _ = target;
            true
        }
    }
}
fn invalidate(d: &mut AppStateData) {
    d.generation = d.generation.wrapping_add(1);
    d.buffer.clear();
    d.last_input = None;
}
#[tauri::command]
pub fn input_status(state: tauri::State<AppState>) -> Result<Status, String> {
    let d = state.lock().map_err(|_| "Input state unavailable")?;
    let mut s = d.input.status.clone();
    if d.input.checked.elapsed() > Duration::from_secs(2) {
        s.field = Field::Unknown
    }
    Ok(s)
}
#[tauri::command]
pub fn set_input_policy(
    app: AppHandle,
    mut policy: Policy,
    temporary: BTreeSet<String>,
) -> Result<(), String> {
    policy.excluded = normalize(policy.excluded)?;
    let mut temporary = normalize(temporary)?;
    temporary.retain(|n| !policy.excluded.contains(n));
    let file = app.state::<File>();
    let path = file.0.lock().map_err(|_| "Settings unavailable")?;
    let state = app.state::<AppState>();
    let old = {
        let d = state.lock().map_err(|_| "Input state unavailable")?;
        if !d.input.status.error.is_empty() {
            return Err(d.input.status.error.clone());
        }
        d.input.status.policy.clone()
    };
    if policy != old {
        if read(&path)? != old {
            return Err("Настройки изменились на диске. Перезапустите приложение.".into());
        }
        storage::atomic(&path, storage::encode(&policy)?.as_bytes())?;
    }
    let mut d = state.lock().map_err(|_| "Input state unavailable")?;
    d.input.status.policy = policy;
    d.input.status.temporary = temporary;
    invalidate(&mut d);
    #[cfg(windows)]
    delivery::cancel_render();
    Ok(())
}
pub fn listener_failed(state: &AppState, message: String) {
    if let Ok(mut d) = state.lock() {
        d.input.status.listener = "failed".into();
        d.input.status.listener_error = message;
        invalidate(&mut d)
    }
}

#[cfg(windows)]
use windows::Win32::{
    System::Com::*,
    UI::Accessibility::{CUIAutomation, IUIAutomation},
};
#[cfg(windows)]
pub fn native_password(t: Target) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let h = t.field as _;
        let mut class = [0u16; 96];
        let n = GetClassNameW(h, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]).to_ascii_lowercase();
        (class == "edit" || class.contains("richedit") || class.starts_with("windowsforms10.edit"))
            && GetWindowLongW(h, GWL_STYLE) & ES_PASSWORD != 0
    }
}
#[cfg(windows)]
fn executable(pid: u32) -> String {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
            .rsplit('\\')
            .next()
            .unwrap_or("")
            .to_lowercase()
    }
}
#[cfg(windows)]
fn inspect(ui: Option<&IUIAutomation>) -> Option<(Target, String, Field)> {
    let t = capture()?;
    let app = executable(t.pid);
    let field = if native_password(t) {
        Field::Password
    } else {
        // Ask only for the password flag. Never fetch the value or accessible name.
        match ui.and_then(|u| unsafe { u.GetFocusedElement().ok()?.CurrentIsPassword().ok() }) {
            Some(flag) if flag.as_bool() => Field::Password,
            Some(_) => Field::Normal,
            None => Field::Unknown,
        }
    };
    (capture() == Some(t)).then_some((t, app, field))
}
#[cfg(windows)]
pub fn monitor(state: AppState) {
    let (tx, rx) = mpsc::sync_channel::<Probe>(8);
    if let Ok(mut d) = state.lock() {
        d.input.probe = Some(tx)
    }
    thread::spawn(move || {
        let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let ui: Option<IUIAutomation> =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok();
        loop {
            let reply = match rx.recv_timeout(Duration::from_millis(150)) {
                Ok(Probe::Confirm(r)) => Some(r),
                Ok(Probe::Refresh) => {
                    // Low-level hooks run before the receiving control processes the event.
                    thread::sleep(Duration::from_millis(24));
                    None
                }
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => break,
            };
            let revision = match state.lock() {
                Ok(d) => d.input.focus_revision,
                Err(_) => break,
            };
            let sample = inspect(ui.as_ref());
            if let Ok(mut d) = state.lock() {
                if revision != d.input.focus_revision {
                    continue;
                }
                let previous = d.input.observed;
                if previous.is_some()
                    && (sample.as_ref().map(|v| v.0) != previous
                        || sample.as_ref().is_some_and(|v| v.2 != Field::Normal))
                {
                    delivery::cancel_render();
                }
                d.input.checked = Instant::now();
                d.input.observed = sample.as_ref().map(|v| v.0);
                if let Some((t, ref app, field)) = sample {
                    d.input.status.last_app = app.clone();
                    d.input.status.field = field;
                    if !d.buffer.is_empty()
                        && (previous != Some(t) || !d.input.allowed(app, field, true))
                    {
                        invalidate(&mut d)
                    }
                } else if !d.buffer.is_empty() {
                    invalidate(&mut d)
                }
            }
            if let Some(r) = reply {
                let _ = r.send(sample);
            }
        }
        drop(ui);
        if initialized {
            unsafe { CoUninitialize() }
        }
    });
}
// Called only on replacement workers, never on the keyboard hook or UI thread.
#[cfg(windows)]
pub fn confirm(state: &AppState, dest: Destination, automatic: bool) -> bool {
    let Some(tx) = state.lock().ok().and_then(|d| d.input.probe.clone()) else {
        return false;
    };
    if !dest.matches() {
        return false;
    }
    let (send, recv) = mpsc::sync_channel(1);
    if tx.try_send(Probe::Confirm(send)).is_err() {
        return false;
    }
    let Ok(Some((target, app, field))) = recv.recv_timeout(Duration::from_millis(450)) else {
        return false;
    };
    Some(target) == dest.target
        && dest.matches()
        && state
            .lock()
            .is_ok_and(|d| dest.current(&d, automatic) && d.input.allowed(&app, field, automatic))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn input() -> Input {
        Input::new(&std::env::temp_dir().join(random_uuid_v4()))
    }
    #[test]
    fn password_and_unknown_block_both_paths() {
        let g = input();
        for auto in [true, false] {
            for field in [Field::Password, Field::Unknown] {
                assert!(!g.allowed("chrome.exe", field, auto))
            }
        }
    }
    #[test]
    fn exclusions_and_manual_mode_keep_picker() {
        let mut g = input();
        g.status
            .policy
            .excluded
            .insert(name(" Chrome.EXE ").unwrap());
        g.status.temporary.insert(name("notepad").unwrap());
        for n in ["chrome.exe", "notepad.exe"] {
            assert!(!g.allowed(n, Field::Normal, true));
            assert!(g.allowed(n, Field::Normal, false))
        }
        assert!(g.allowed("other.exe", Field::Normal, true));
        g.status.policy.manual_only = true;
        assert!(!g.allowed("other.exe", Field::Normal, true));
        assert!(g.allowed("other.exe", Field::Normal, false));
        assert!(name("*.exe").is_err());
        assert!(name("C:\\test.exe").is_err());
    }
    #[test]
    fn listener_waits_for_evidence_and_never_masks_a_failure() {
        let mut g = input();
        assert_eq!(g.status.listener, "waiting");
        g.key_seen();
        assert_eq!(g.status.listener, "running");
        g.status.listener = "failed".into();
        g.key_seen();
        assert_eq!(g.status.listener, "failed");
    }
    #[test]
    fn invalid_settings_block_automatic_input() {
        let path = std::env::temp_dir().join(random_uuid_v4());
        fs::write(&path, b"{").unwrap();
        let g = Input::new(&path);
        assert!(!g.status.error.is_empty());
        assert!(!g.allowed("app.exe", Field::Normal, true));
        assert_eq!(fs::read(&path).unwrap(), b"{");
        fs::remove_file(path).unwrap()
    }
}
