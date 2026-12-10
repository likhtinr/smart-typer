//! Queue replacement in one batch after validating the destination and preparing the payload.
use super::*;
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
#[path = "paste.rs"]
mod paste;
// A browser can reuse one native focus handle across multiple conversations.
// Keep invalidating delayed rendering even after Ctrl+V has entered the input queue.
static NAVIGATION: AtomicU64 = AtomicU64::new(0);
pub fn cancel_render() {
    NAVIGATION.fetch_add(1, Ordering::SeqCst);
}
// The low-level keyboard hook sees our Backspaces too. Only exempt the
// expected prefix of the current serialized paste, never a later user edit.
static PASTE_ERASES: AtomicU64 = AtomicU64::new(0);
// Keep the original generation for the entire attachment sequence. Ignore only
// the ordered key-downs we are about to send, including on the first paste.
// Zero means waiting for a reader. MAX means no attachment sequence.
const INACTIVE: u64 = u64::MAX;
static EXPECTED: AtomicU64 = AtomicU64::new(INACTIVE);
fn consume_expected(event: &EventType, remaining: &AtomicU64) -> bool {
    use RdevKey::*;
    remaining
        .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| match (n, event) {
            (INACTIVE, _) => None,
            (1, EventType::KeyPress(KeyV)) => Some(0),
            (2, EventType::KeyPress(ControlLeft | ControlRight | Unknown(17))) => Some(1),
            (3.., EventType::KeyPress(Backspace)) => Some(n - 1),
            _ => None,
        })
        .is_ok()
}
struct PasteEraseGuard;
impl Drop for PasteEraseGuard {
    fn drop(&mut self) {
        EXPECTED.store(INACTIVE, Ordering::SeqCst);
        PASTE_ERASES.store(0, Ordering::SeqCst);
    }
}
fn cancels_render(event: &EventType, remaining: &AtomicU64) -> bool {
    use RdevKey::*;
    match event {
        EventType::KeyPress(Backspace) => remaining
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_err(),
        EventType::KeyPress(ControlLeft | ControlRight | KeyV | Unknown(231)) => {
            remaining.store(0, Ordering::SeqCst);
            false
        }
        EventType::ButtonPress(_) | EventType::KeyPress(_) => true,
        _ => false,
    }
}
pub fn observe(event: &EventType) -> bool {
    if EXPECTED.load(Ordering::SeqCst) != INACTIVE {
        if consume_expected(event, &EXPECTED) {
            return true;
        }
        if matches!(event, EventType::ButtonPress(_) | EventType::KeyPress(_)) {
            cancel_render();
        }
    } else if cancels_render(event, &PASTE_ERASES) {
        cancel_render();
    }
    false
}
pub(crate) use paste::{count as backup_count, has_backup, resolve, PENDING};
pub const LOST: &str = "Окно или поле ввода изменилось. Проверьте текст перед ручной вставкой.";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    window: isize,
    pub(super) field: isize,
    pub(super) pid: u32,
    thread: u32,
}
pub fn capture() -> Option<Target> {
    unsafe {
        let w = GetForegroundWindow();
        let target = inspect(w)?;
        (target.pid != std::process::id() && GetForegroundWindow() == w).then_some(target)
    }
}
unsafe fn inspect(w: HWND) -> Option<Target> {
    unsafe {
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(w, &mut pid);
        if w.is_null() || thread == 0 {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info) == 0
            || info.hwndFocus.is_null()
            || info.hwndActive != w
        {
            return None;
        }
        Some(Target {
            window: w as isize,
            field: info.hwndFocus as isize,
            pid,
            thread,
        })
    }
}
pub fn return_from(app: &AppHandle, label: &str, target: Option<Target>) -> bool {
    let Some(t) = target else { return false };
    let Some(panel) = app.get_webview_window(label).and_then(|w| w.hwnd().ok()) else {
        return false;
    };
    unsafe {
        if GetForegroundWindow() != panel.0 {
            return false;
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(t.window as HWND, &mut pid) != t.thread || pid != t.pid {
            return false;
        }
        SetForegroundWindow(t.window as HWND) != 0
    }
}
pub fn clip() -> Result<String, String> {
    for _ in 0..4 {
        if let Ok(s) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            return Ok(s);
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err("Для этого шаблона нужен доступный текст в буфере обмена.".into())
}
fn key(v: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: v,
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
fn tap(out: &mut Vec<INPUT>, v: u16, scan: u16, flags: u32) {
    out.push(key(v, scan, flags));
    out.push(key(v, scan, flags | KEYEVENTF_KEYUP));
}
fn arrows(n: usize, out: &mut Vec<INPUT>) {
    for _ in 0..n {
        tap(
            out,
            VK_LEFT,
            0x4b,
            KEYEVENTF_EXTENDEDKEY | KEYEVENTF_SCANCODE,
        )
    }
}
fn batch(len: usize, text: Option<&str>, left: usize) -> Vec<INPUT> {
    let mut out = vec![];
    // Both paths erase exactly the matched trigger, including its activation
    // prefix. Building the batch has no side effects. Dispatch only after
    // preparing the payload and rechecking focus and clipboard ownership.
    for _ in 0..len {
        tap(&mut out, VK_BACK, 0x0e, 0);
    }
    if let Some(s) = text {
        for unit in s.encode_utf16() {
            tap(&mut out, 0, unit, KEYEVENTF_UNICODE)
        }
        arrows(left, &mut out);
    } else {
        out.push(key(VK_CONTROL, 0x1d, 0));
        tap(&mut out, b'V' as u16, 0x2f, 0);
        out.push(key(VK_CONTROL, 0x1d, KEYEVENTF_KEYUP));
    }
    out
}
fn idle() -> bool {
    [
        VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_LBUTTON, VK_RBUTTON,
    ]
    .iter()
    .all(|v| unsafe { GetAsyncKeyState(*v as i32) >= 0 })
}
fn send(events: &[INPUT], valid: &dyn Fn() -> bool) -> Result<(), String> {
    if !valid() || !idle() {
        return Err(LOST.into());
    }
    let n = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if n as usize != events.len() {
        // A partial paste batch can leave our Ctrl key held.
        if events[..n as usize]
            .iter()
            .rev()
            .find(|e| unsafe { e.Anonymous.ki.wVk == VK_CONTROL })
            .is_some_and(|e| unsafe { e.Anonymous.ki.dwFlags & KEYEVENTF_KEYUP == 0 })
        {
            let release = key(VK_CONTROL, 0x1d, KEYEVENTF_KEYUP);
            unsafe {
                SendInput(1, &release, size_of::<INPUT>() as i32);
            }
        }
        return Err("Windows не приняла весь ввод. Проверьте поле перед повтором.".into());
    }
    Ok(())
}
pub fn insert(
    text: &str,
    len: usize,
    left: usize,
    images: &[images::Screenshot],
    valid: impl Fn() -> bool,
    same_field: impl Fn() -> bool,
    epoch: impl Fn() -> u64,
) -> Result<(), String> {
    insert_with(
        text, len, left, images, valid, same_field, epoch, idle, send,
    )
}

// Inject the destination for end-to-end tests without touching the user's
// focus, keyboard or clipboard.
fn insert_with(
    text: &str,
    len: usize,
    left: usize,
    images: &[images::Screenshot],
    valid: impl Fn() -> bool,
    same_field: impl Fn() -> bool,
    epoch: impl Fn() -> u64,
    idle: impl Fn() -> bool,
    mut send: impl FnMut(&[INPUT], &dyn Fn() -> bool) -> Result<(), String>,
) -> Result<(), String> {
    if text.is_empty() || text.contains('\0') {
        return Err("Пустой или недопустимый текст. Сокращение сохранено.".into());
    }
    for _ in 0..12 {
        if idle() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    if !valid() {
        return Err(LOST.into());
    }
    if images.is_empty()
        && !text.chars().any(char::is_control)
        && text.encode_utf16().count() <= 2048
    {
        return send(&batch(len, Some(text), left), &valid);
    }
    let navigation = NAVIGATION.load(Ordering::SeqCst);
    let events = batch(len, None, 0);
    let paste_only = batch(0, None, 0);
    let mut after = 0;
    let _reset = PasteEraseGuard;
    if !images.is_empty() {
        EXPECTED.store(0, Ordering::SeqCst);
    }
    let mut dispatched = false;
    paste::with_attachments(
        text,
        images,
        |index| {
            let first = index == 0;
            let erase = if first { len as u64 } else { 0 };
            send(if first { &events } else { &paste_only }, &|| {
                if !paste::still_owned()
                    || !valid()
                    || navigation != NAVIGATION.load(Ordering::SeqCst)
                    || !same_field()
                {
                    return false;
                }
                if images.is_empty() {
                    PASTE_ERASES.store(erase, Ordering::SeqCst);
                } else {
                    EXPECTED.store(erase + 2, Ordering::SeqCst);
                }
                true
            })?;
            dispatched = true;
            after = epoch();
            Ok(())
        },
        &same_field,
    )
    .map_err(|reason| {
        if dispatched && len > 0 && images.is_empty() {
            format!(
                "{reason} Сокращение могло уже удалиться. Проверьте поле перед ручной вставкой."
            )
        } else {
            reason
        }
    })?;
    if left > 0
        && epoch() == after
        && same_field()
        && (images.is_empty() || (valid() && navigation == NAVIGATION.load(Ordering::SeqCst)))
    {
        let mut keys = vec![];
        arrows(left, &mut keys);
        send(&keys, &|| same_field() && epoch() == after)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_batch_removes_only_the_trigger_and_never_sends_enter() {
        let b = batch(2, Some("Я🙂"), 1);
        let k: Vec<_> = b.iter().map(|e| unsafe { e.Anonymous.ki }).collect();
        assert!(!k.iter().any(|e| e.wVk == VK_RETURN));
        assert_eq!(
            k.iter()
                .filter(|e| e.wVk == VK_BACK && e.dwFlags == 0)
                .count(),
            2
        );
        assert_eq!(
            k.iter()
                .filter(|e| e.dwFlags == KEYEVENTF_UNICODE)
                .map(|e| e.wScan)
                .collect::<Vec<_>>(),
            "Я🙂".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(k[3].dwFlags, KEYEVENTF_KEYUP);
        assert_eq!(k.last().unwrap().wVk, VK_LEFT);
    }
    #[test]
    fn picker_direct_input_never_erases() {
        assert!(batch(0, Some("demo"), 0)
            .iter()
            .all(|e| unsafe { e.Anonymous.ki.wVk != VK_BACK }));
    }
    #[test]
    fn only_expected_backspaces_are_exempt_from_paste_cancellation() {
        let n = AtomicU64::new(5);
        let back = EventType::KeyPress(RdevKey::Backspace);
        for _ in 0..5 {
            assert!(!cancels_render(&back, &n));
        }
        assert!(cancels_render(&back, &n));
        n.store(2, Ordering::SeqCst);
        assert!(!cancels_render(
            &EventType::KeyPress(RdevKey::ControlLeft),
            &n
        ));
        assert!(cancels_render(&back, &n));
        assert!(cancels_render(&EventType::KeyPress(RdevKey::Tab), &n));
    }
    #[test]
    fn attachment_sequence_exempts_only_expected_keys() {
        use RdevKey::*;
        let n = AtomicU64::new(4);
        for key in [Backspace, Backspace, ControlLeft, KeyV] {
            assert!(consume_expected(&EventType::KeyPress(key), &n));
        }
        for key in [KeyV, ControlLeft, Backspace, Tab] {
            assert!(!consume_expected(&EventType::KeyPress(key), &n));
        }
        n.store(2, Ordering::SeqCst);
        assert!(!consume_expected(&EventType::KeyPress(Backspace), &n));
        assert!(consume_expected(&EventType::KeyPress(ControlLeft), &n));
        assert!(consume_expected(&EventType::KeyPress(KeyV), &n));
        assert_eq!(n.load(Ordering::SeqCst), 0);
        let keys = batch(0, None, 0);
        let pressed: Vec<_> = keys
            .iter()
            .map(|k| unsafe { k.Anonymous.ki })
            .filter(|k| k.dwFlags & KEYEVENTF_KEYUP == 0)
            .map(|k| k.wVk)
            .collect();
        assert_eq!(pressed, vec![VK_CONTROL, b'V' as u16]);
    }
    #[test]
    fn rejected_focus_never_injects() {
        assert!(send(&[], &|| false).is_err())
    }
    #[test]
    fn multiline_uses_paste_without_enter() {
        let b = batch(0, None, 0);
        assert_eq!(b.len(), 4);
        assert_eq!(unsafe { b[1].Anonymous.ki.wVk }, 86);
    }
}
pub fn our_window() -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        pid == std::process::id()
    }
}

#[test]
fn two_fields_and_closed_window_on_private_desktop() {
    private_desktop(|w, a, b| unsafe {
        SetActiveWindow(w);
        SetFocus(a);
        let first = inspect(w).unwrap();
        assert!(!guard::native_password(first));
        let secret = CreateWindowExW(
            0,
            windows_sys::core::w!("EDIT"),
            null_mut(),
            WS_CHILD | WS_VISIBLE | ES_PASSWORD as u32,
            0,
            0,
            160,
            20,
            w,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(!secret.is_null());
        SetFocus(secret);
        assert!(guard::native_password(inspect(w).unwrap()));
        DestroyWindow(secret);
        SetFocus(b);
        let second = inspect(w).unwrap();
        assert_eq!(first.window, second.window);
        assert_ne!(first, second);
        let other = CreateWindowExW(
            0,
            windows_sys::core::w!("EDIT"),
            null_mut(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            0,
            0,
            200,
            120,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(!other.is_null());
        SetActiveWindow(other);
        SetFocus(other);
        assert_ne!(inspect(other), Some(first));
        assert!(inspect(w).is_none());
        DestroyWindow(other);
    });
}

#[test]
fn email_replaces_the_whole_trigger_in_windows_edit() {
    private_desktop(|_, field, _| unsafe {
        for (activation, trigger, typed) in [
            ("!", "eml", "!eml"),
            ("none", "eml", "eml"),
            (";", "почта", ";почта"),
        ] {
            let rules: Vec<ShortcutRule> = serde_json::from_value(serde_json::json!([{
                "id":"email","trigger":trigger,"description":"","activation":activation,
                "contents":["ivan.petrov@example.com"]
            }]))
            .unwrap();
            let original = format!("Контакт {} после", typed);
            let wide: Vec<_> = original.encode_utf16().chain([0]).collect();
            SetWindowTextW(field, wide.as_ptr());
            let caret = format!("Контакт {}", typed).encode_utf16().count();
            const EM_SETSEL_MSG: u32 = 0xb1;
            SendMessageW(field, EM_SETSEL_MSG, caret, caret as isize);
            let (rule, matched) = find_match(&rules, typed).unwrap();
            // Replay the character messages in a real EDIT without injecting
            // any global keys into the user's active desktop.
            for event in batch(matched.chars().count(), Some(&rule.contents[0]), 0) {
                let k = event.Anonymous.ki;
                if k.dwFlags & KEYEVENTF_KEYUP != 0 {
                    continue;
                }
                let ch = if k.dwFlags & KEYEVENTF_UNICODE != 0 {
                    k.wScan
                } else {
                    assert_eq!(
                        k.wVk, VK_BACK,
                        "unexpected navigation during direct replacement"
                    );
                    VK_BACK
                };
                SendMessageW(field, WM_CHAR, ch as usize, 1);
            }
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(field, buf.as_mut_ptr(), buf.len() as i32);
            assert_eq!(
                String::from_utf16(&buf[..n as usize]).unwrap(),
                "Контакт ivan.petrov@example.com после"
            );
        }
    });
}

#[test]
fn multiline_replaces_prefix_and_trigger_without_enter() {
    private_desktop(|window, _, _| unsafe {
        let field = CreateWindowExW(
            0,
            windows_sys::core::w!("EDIT"),
            null_mut(),
            WS_CHILD | WS_VISIBLE | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32,
            0,
            0,
            180,
            90,
            window,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(!field.is_null());
        let rules: Vec<ShortcutRule> = serde_json::from_value(serde_json::json!([{
            "id":"demo","trigger":"оред","description":"","activation":"!",
            "contents":["Первая строка\nВторая строка"]
        }]))
        .unwrap();
        let (rule, matched) = find_match(&rules, "До !оред").unwrap();
        let start: Vec<_> = "До !оред после".encode_utf16().chain([0]).collect();
        SetWindowTextW(field, start.as_ptr());
        let caret = "До !оред".encode_utf16().count();
        SendMessageW(field, 0xb1, caret, caret as isize); // EM_SETSEL
        let text: Vec<_> = rule.contents[0]
            .replace('\n', "\r\n")
            .encode_utf16()
            .chain([0])
            .collect();
        // Replay the editor's response to Ctrl+V without touching the user's clipboard.
        let mut ctrl = false;
        for event in batch(matched.chars().count(), None, 0) {
            let k = event.Anonymous.ki;
            let down = k.dwFlags & KEYEVENTF_KEYUP == 0;
            match k.wVk {
                VK_CONTROL => ctrl = down,
                VK_BACK if !ctrl => {
                    if down {
                        SendMessageW(field, WM_CHAR, VK_BACK as usize, 1);
                    }
                }
                86 if ctrl => {
                    if down {
                        SendMessageW(field, 0xc2, 1, text.as_ptr() as isize);
                    }
                } // EM_REPLACESEL
                other => panic!("unexpected key {other}"),
            }
        }
        assert!(!ctrl);
        let mut buf = [0u16; 128];
        let n = GetWindowTextW(field, buf.as_mut_ptr(), buf.len() as i32);
        assert_eq!(
            String::from_utf16(&buf[..n as usize]).unwrap(),
            "До Первая строка\r\nВторая строка после"
        );
    })
}

#[cfg(test)]
fn private_desktop(check: impl FnOnce(HWND, HWND, HWND) + Send + 'static) {
    #[link(name = "user32")]
    extern "system" {
        fn CreateDesktopW(
            name: *const u16,
            device: *const u16,
            mode: *const std::ffi::c_void,
            flags: u32,
            access: u32,
            sa: *const std::ffi::c_void,
        ) -> HANDLE;
        fn SetThreadDesktop(h: HANDLE) -> i32;
    }
    // Never switch the user's desktop or send global input during this test.
    thread::spawn(move || unsafe {
        let name: Vec<u16> = format!("ShustFocus{}\0", random_uuid_v4())
            .encode_utf16()
            .collect();
        let desktop = CreateDesktopW(
            name.as_ptr(),
            null_mut(),
            null_mut(),
            0,
            0x02000000,
            null_mut(),
        );
        assert!(!desktop.is_null());
        assert_ne!(SetThreadDesktop(desktop), 0);
        let create = |class, style, parent| {
            CreateWindowExW(
                0,
                class,
                null_mut(),
                style,
                0,
                0,
                200,
                120,
                parent,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        let w = create(
            windows_sys::core::w!("STATIC"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            null_mut(),
        );
        let a = create(
            windows_sys::core::w!("EDIT"),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            w,
        );
        let b = create(windows_sys::core::w!("EDIT"), WS_CHILD | WS_VISIBLE, w);
        assert!(!w.is_null() && !a.is_null() && !b.is_null());
        check(w, a, b);
        DestroyWindow(w);
        assert!(inspect(w).is_none());
    })
    .join()
    .unwrap();
}
