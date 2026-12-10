//! Delayed CF_UNICODETEXT. Never take ownership of rich/unknown clipboard formats.
//! Compare ownership while OpenClipboard is held, including on error paths.
use super::*;
#[cfg(not(test))]
use os::*;
use std::cell::RefCell;
use windows_sys::Win32::System::{DataExchange as os, Memory::*};
#[cfg(test)]
#[path = "paste_fake.rs"]
mod fake;
#[cfg(test)]
use fake::*;
fn current_target() -> Option<Target> {
    #[cfg(test)]
    if !fake::NATIVE.load(Ordering::SeqCst) {
        return None;
    }
    capture()
}
thread_local! {static RECOVERY:RefCell<Option<String>>=const{RefCell::new(None)};}
pub(super) fn take_recovery() -> Option<String> {
    RECOVERY.with(|c| c.take())
}
unsafe fn decode_text(h: HGLOBAL) -> Option<String> {
    if h.is_null() {
        return None;
    }
    let n = GlobalSize(h);
    let p = GlobalLock(h);
    if p.is_null() {
        return None;
    }
    let units = std::slice::from_raw_parts(p.cast::<u16>(), n / 2);
    let end = units.iter().position(|v| *v == 0).unwrap_or(units.len());
    let result = String::from_utf16_lossy(&units[..end]);
    GlobalUnlock(h);
    Some(result)
}
// Ignore identifiable background clipboard readers. Some editors open with NULL.
unsafe fn reader_allowed(target: Option<Target>) -> bool {
    let w = GetOpenClipboardWindow();
    if w.is_null() {
        return true;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    target.is_some_and(|t| t.pid == pid)
}
const TEXT: u32 = 13;
const BUSY: &str = "Буфер обмена занят. Повторите вставку.";
const RICH:&str="В буфере есть изображение, файл или форматированный текст. Для сохранности буфера используйте ручную вставку.";
const FAILED: &str = "Не удалось подготовить буфер обмена.";
const CHANGED: &str = "Буфер изменился. Новое содержимое оставлено без изменений. Проверьте поле.";
struct Open;
impl Open {
    fn acquire(w: HWND) -> Result<Self, String> {
        for _ in 0..15 {
            if unsafe { OpenClipboard(w) } != 0 {
                return Ok(Self);
            }
            pump();
            thread::sleep(Duration::from_millis(12));
        }
        Err(BUSY.into())
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
struct Block(HGLOBAL);
impl Drop for Block {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}
impl Block {
    fn new(bytes: &[u8]) -> Result<Self, String> {
        unsafe {
            let b = Self(GlobalAlloc(GMEM_MOVEABLE, bytes.len()));
            if b.0.is_null() {
                return Err(FAILED.into());
            }
            let ptr = GlobalLock(b.0);
            if ptr.is_null() {
                return Err(FAILED.into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            GlobalUnlock(b.0);
            Ok(b)
        }
    }
    fn publish(&mut self, format: u32) -> bool {
        unsafe {
            if SetClipboardData(format, self.0).is_null() {
                return false;
            }
            self.0 = null_mut();
            true
        }
    }
}
fn plain(f: u32) -> bool {
    matches!(f, 1 | 7 | 13 | 16)
}
fn snapshot() -> Result<Vec<(u32, Block)>, String> {
    unsafe {
        let mut formats = vec![];
        let mut f = 0;
        loop {
            SetLastError(0);
            f = EnumClipboardFormats(f);
            if f == 0 {
                if GetLastError() != 0 {
                    return Err(FAILED.into());
                }
                break;
            }
            if !plain(f) {
                return Err(RICH.into());
            }
            formats.push(f)
        }
        // Save Unicode first, including any text Windows synthesized from ANSI.
        formats.sort_by_key(|f| *f != TEXT);
        let mut saved = vec![];
        for f in formats {
            let h = GetClipboardData(f);
            if h.is_null() {
                return Err(FAILED.into());
            }
            let n = GlobalSize(h);
            if n == 0 || n > 32 * 1024 * 1024 {
                return Err(FAILED.into());
            }
            let p = GlobalLock(h);
            if p.is_null() {
                return Err(FAILED.into());
            }
            let b = Block::new(std::slice::from_raw_parts(p.cast(), n));
            GlobalUnlock(h);
            saved.push((f, b?));
        }
        Ok(saved)
    }
}
struct Render {
    navigation: u64,
    block: Block,
    read: Option<Instant>,
    sequence: u32,
    target: Option<Target>,
    owner: HWND,
}
thread_local! {static DATA:RefCell<Option<Render>>=const{RefCell::new(None)};}
unsafe extern "system" fn proc(w: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    if msg == WM_RENDERFORMAT && a == TEXT as usize {
        DATA.with(|cell| {
            let Ok(mut state) = cell.try_borrow_mut() else {
                return;
            };
            if let Some(r) = state.as_mut() {
                if r.navigation == NAVIGATION.load(Ordering::SeqCst)
                    && r.owner == w
                    && r.read.is_none()
                    && r.target == current_target()
                    && !r.target.is_some_and(guard::native_password)
                    && reader_allowed(r.target)
                    && GetClipboardOwner() == w
                    && r.block.publish(TEXT)
                {
                    r.sequence = GetClipboardSequenceNumber();
                    r.read = Some(Instant::now());
                }
            }
        });
        return 0;
    }
    DefWindowProcW(w, msg, a, b)
}
struct Owner(HWND);
impl Owner {
    fn new() -> Result<Self, String> {
        unsafe {
            let w = CreateWindowExW(
                0,
                windows_sys::core::w!("STATIC"),
                null_mut(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if w.is_null() {
                return Err(FAILED.into());
            }
            let owner = Self(w);
            if SetWindowLongPtrW(w, GWLP_WNDPROC, proc as *const () as isize) == 0 {
                return Err(FAILED.into());
            }
            Ok(owner)
        }
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
        DATA.with(|c| *c.borrow_mut() = None);
    }
}
fn pump() {
    #[cfg(test)]
    fake::tick();
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&m);
        }
    }
}
fn unchanged(owner: bool, expected: u32, current: u32) -> bool {
    owner && expected == current
}
fn ours(w: HWND) -> bool {
    DATA.with(|c| {
        c.borrow().as_ref().is_some_and(|r| unsafe {
            unchanged(
                GetClipboardOwner() == w,
                r.sequence,
                GetClipboardSequenceNumber(),
            )
        })
    })
}
pub(super) fn still_owned() -> bool {
    DATA.with(|c| c.borrow().as_ref().is_some_and(|r| ours(r.owner)))
}
fn restore(w: HWND, saved: &mut [(u32, Block)]) -> Result<(), String> {
    for _ in 0..25 {
        if let Ok(_open) = Open::acquire(w) {
            if !ours(w) {
                return Err(CHANGED.into());
            }
            if unsafe { EmptyClipboard() } == 0 {
                continue;
            }
            let mut ok = true;
            for (f, b) in saved.iter_mut() {
                ok &= b.publish(*f)
            }
            return if ok {
                Ok(())
            } else {
                Err("Не удалось вернуть все текстовые форматы буфера.".into())
            };
        }
    }
    Err("Не удалось восстановить буфер. Проверьте его содержимое.".into())
}
pub(super) fn with_text(
    text: &str,
    mut send: impl FnMut() -> Result<(), String>,
    same: &impl Fn() -> bool,
) -> Result<(), String> {
    let w = Owner::new()?;
    let bytes: Vec<u8> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let block = Block::new(&bytes)?;
    let open = Open::acquire(w.0)?;
    let mut saved = snapshot()?;
    if !same() {
        return Err(LOST.into());
    }
    let navigation = NAVIGATION.load(Ordering::SeqCst);
    let target = current_target();
    let original = saved
        .iter()
        .find(|(f, _)| *f == TEXT)
        .and_then(|(_, b)| unsafe { decode_text(b.0) });
    if unsafe { EmptyClipboard() } == 0 {
        return Err(FAILED.into());
    }
    unsafe {
        SetClipboardData(TEXT, null_mut());
    }
    drop(open);
    DATA.with(|c| {
        *c.borrow_mut() = Some(Render {
            block,
            read: None,
            sequence: unsafe { GetClipboardSequenceNumber() },
            target,
            navigation,
            owner: w.0,
        })
    });
    let result = (|| {
        if !ours(w.0) || unsafe { IsClipboardFormatAvailable(TEXT) } == 0 {
            return Err(FAILED.into());
        }
        send()?;
        let start = Instant::now();
        loop {
            pump();
            if !ours(w.0) {
                return Err(CHANGED.into());
            }
            if !same() || navigation != NAVIGATION.load(Ordering::SeqCst) {
                return Err(LOST.into());
            }
            if let Some(at) = DATA.with(|c| c.borrow().as_ref().and_then(|r| r.read)) {
                if at.elapsed() >= Duration::from_millis(350) {
                    return Ok(());
                }
            } else if start.elapsed() > Duration::from_secs(3) {
                return Err("Редактор не запросил текст. Проверьте поле.".into());
            }
            thread::sleep(Duration::from_millis(8));
        }
    })();
    if let Err(e) = restore(w.0, &mut saved) {
        if e != CHANGED || unsafe { GetClipboardOwner() == w.0 } {
            RECOVERY.with(|c| *c.borrow_mut() = original)
        }
        return Err(e);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuse_images_files_html_and_custom_formats() {
        for f in [2, 8, 15, 17, 0xc001] {
            assert!(!plain(f))
        }
    }
    #[test]
    fn never_overwrite_new_copy() {
        assert!(!unchanged(true, 1, 2));
        assert!(!unchanged(false, 1, 1));
        assert!(unchanged(true, 1, 1))
    }
}

// A separate process and a private Windows window station are mandatory here.
// Never fall back to the interactive clipboard, even when setup fails.
#[cfg(test)]
mod native {
    use super::*;
    use std::process::Command;
    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowStationW(
            name: *const u16,
            flags: u32,
            access: u32,
            sa: *const std::ffi::c_void,
        ) -> HANDLE;
        fn SetProcessWindowStation(h: HANDLE) -> i32;
        fn GetProcessWindowStation() -> HANDLE;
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
    fn isolate() {
        unsafe {
            let old = GetProcessWindowStation();
            let name: Vec<u16> = format!("ShustTest-{}-{}\0", std::process::id(), random_uuid_v4())
                .encode_utf16()
                .collect();
            let station = CreateWindowStationW(name.as_ptr(), 1, 0x02000000, null_mut());
            assert!(
                !station.is_null(),
                "private station: {}",
                std::io::Error::last_os_error()
            );
            assert_ne!(SetProcessWindowStation(station), 0);
            assert_ne!(GetProcessWindowStation(), old);
            assert_eq!(GetProcessWindowStation(), station);
            let desktop = CreateDesktopW(
                windows_sys::core::w!("Test"),
                null_mut(),
                null_mut(),
                0,
                0x000f01ff,
                null_mut(),
            );
            assert!(
                !desktop.is_null(),
                "private desktop: {}",
                std::io::Error::last_os_error()
            );
            assert_ne!(SetThreadDesktop(desktop), 0);
        }
    }
    fn bytes(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }
    fn put(w: HWND, f: u32, b: &[u8]) {
        let _open = Open::acquire(w).unwrap();
        assert_ne!(unsafe { EmptyClipboard() }, 0);
        assert!(Block::new(b).unwrap().publish(f))
    }
    fn get() -> String {
        unsafe {
            let _open = Open::acquire(null_mut()).unwrap();
            let h = GetClipboardData(TEXT);
            assert!(!h.is_null(), "no text");
            let ptr = GlobalLock(h);
            assert!(!ptr.is_null());
            let v = std::slice::from_raw_parts(ptr.cast::<u16>(), GlobalSize(h) / 2);
            let text = String::from_utf16(&v[..v.iter().position(|x| *x == 0).unwrap()]).unwrap();
            GlobalUnlock(h);
            text
        }
    }
    #[test]
    #[ignore = "requires permission to create a private Windows window station"]
    fn private_windows_clipboard() {
        const CHILD: &str = "SHUST_ISOLATED_CLIP_TEST";
        if std::env::var_os(CHILD).is_none() {
            let result = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "delivery::paste::native::private_windows_clipboard",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(
                result.status.success()
                    && String::from_utf8_lossy(&result.stdout).contains("private clipboard passed"),
                "{} {}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            return;
        }
        isolate();
        fake::NATIVE.store(true, Ordering::SeqCst);
        let source = Owner::new().unwrap();
        put(source.0, TEXT, &bytes("Прежний текст 🙂"));
        let mut reader = None;
        let result = with_text(
            "раз\nдва",
            || {
                reader = Some(thread::spawn(|| {
                    thread::sleep(Duration::from_millis(650));
                    get()
                }));
                Ok(())
            },
            &|| true,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(reader.unwrap().join().unwrap(), "раз\r\nдва");
        assert_eq!(get(), "Прежний текст 🙂");
        assert!(with_text("cancel", || Err("blocked".into()), &|| true).is_err());
        assert_eq!(get(), "Прежний текст 🙂");
        assert!(with_text(
            "new",
            || {
                put(source.0, TEXT, &bytes("copied during paste"));
                Ok(())
            },
            &|| true
        )
        .is_err());
        assert_eq!(get(), "copied during paste");
        let html = unsafe { RegisterClipboardFormatW(windows_sys::core::w!("HTML Format")) };
        assert_ne!(html, 0);
        for (f, data) in [
            (html, b"<b>test</b>\0".to_vec()),
            (15, vec![0; 32]),
            (8, vec![0; 44]),
        ] {
            put(source.0, f, &data);
            let seq = unsafe { GetClipboardSequenceNumber() };
            assert!(with_text("no", || panic!("must not inject"), &|| true).is_err());
            assert_eq!(unsafe { GetClipboardSequenceNumber() }, seq);
            assert_ne!(unsafe { IsClipboardFormatAvailable(f) }, 0);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let held = thread::spawn(move || {
            let _o = Open::acquire(null_mut()).unwrap();
            tx.send(()).unwrap();
            thread::sleep(Duration::from_millis(500))
        });
        rx.recv().unwrap();
        assert_eq!(
            with_text("busy", || panic!("must not inject"), &|| true),
            Err(BUSY.into())
        );
        held.join().unwrap();
        println!("private clipboard passed");
    }
}
