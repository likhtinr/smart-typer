//! Delayed text, PNG and DIB. Preserve supported clipboard formats together.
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
#[path = "clipboard_snapshot.rs"]
mod snapshot;
pub(crate) use snapshot::{count, has_backup, resolve, PENDING};
#[cfg(test)]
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
struct Render {
    navigation: u64,
    blocks: Vec<(u32, Block)>,
    read: Option<Instant>,
    sequence: u32,
    target: Option<Target>,
    owner: HWND,
}
thread_local! {static DATA:RefCell<Option<Render>>=const{RefCell::new(None)};}
unsafe extern "system" fn proc(w: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    if msg == WM_DESTROYCLIPBOARD {
        // EmptyClipboard also notifies us when WE advance to the next part.
        // offer() installs fresh state only after that notification returns.
        DATA.with(|c| {
            if let Ok(mut slot) = c.try_borrow_mut() {
                *slot = None;
            }
        });
    }
    if msg == WM_RENDERFORMAT {
        DATA.with(|cell| {
            let Ok(mut state) = cell.try_borrow_mut() else {
                return;
            };
            if let Some(r) = state.as_mut() {
                if r.navigation == NAVIGATION.load(Ordering::SeqCst)
                    && r.owner == w
                    && r.target == current_target()
                    && !r.target.is_some_and(guard::native_password)
                    && reader_allowed(r.target)
                    && GetClipboardOwner() == w
                    && r.blocks.iter_mut().any(|(format, block)| {
                        *format == a as u32 && !block.0.is_null() && block.publish(*format)
                    })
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
// One fresh, private message-only owner window per operation. Windows may
// advance the sequence when CloseClipboard synthesizes text/bitmap formats,
// or after the consumer returns from WM_RENDERFORMAT. A sequence change by
// itself is therefore not evidence of another copy. Revalidate under the
// clipboard lock before every destructive operation. A new owner or a
// WM_DESTROYCLIPBOARD notification always invalidates this offer.
fn owner_live(w: HWND) -> bool {
    unsafe {
        GetClipboardOwner() == w && DATA.with(|c| c.borrow().as_ref().is_some_and(|r| r.owner == w))
    }
}
fn owns_locked(w: HWND) -> bool {
    if !owner_live(w) {
        return false;
    }
    let current = unsafe { GetClipboardSequenceNumber() };
    DATA.with(|c| {
        let mut slot = c.borrow_mut();
        let Some(r) = slot.as_mut() else { return false };
        if unchanged(r.owner == w, r.sequence, current) {
            return true;
        }
        let Ok(formats) = snapshot::enumerate() else {
            return false;
        };
        let text = r.blocks.iter().any(|(f, _)| *f == TEXT);
        let expected = |f: u32| {
            r.blocks.iter().any(|(id, _)| *id == f)
                || if text {
                    matches!(f, 1 | 7 | 16)
                } else {
                    matches!(f, 2 | 17)
                }
        };
        if !r.blocks.iter().all(|(f, _)| formats.contains(f)) || !formats.into_iter().all(expected)
        {
            return false;
        }
        r.sequence = current;
        true
    })
}
pub(super) fn still_owned() -> bool {
    let Some(w) = DATA.with(|c| c.borrow().as_ref().map(|r| r.owner)) else {
        return false;
    };
    if !owner_live(w) {
        return false;
    }
    if DATA.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|r| r.sequence == unsafe { GetClipboardSequenceNumber() })
    }) {
        return true;
    }
    let Ok(_open) = Open::acquire(w) else {
        return false;
    };
    owns_locked(w)
}
fn publish_saved(saved: &mut [(u32, Block)]) -> Result<(), String> {
    if unsafe { EmptyClipboard() } == 0 {
        return Err(FAILED.into());
    }
    for (f, b) in saved {
        if !b.publish(*f) {
            return Err(format!(
                "Windows не вернула формат {} (код ошибки {}).",
                *f,
                unsafe { GetLastError() }
            ));
        }
    }
    Ok(())
}
fn restore(w: HWND, saved: &mut [(u32, Block)]) -> Result<(), String> {
    for _ in 0..5 {
        if let Ok(_open) = Open::acquire(w) {
            if !owns_locked(w) {
                return Err(CHANGED.into());
            }
            return publish_saved(saved);
        }
    }
    Err(BUSY.into())
}
#[cfg(test)]
pub(super) fn with_text(
    text: &str,
    mut send: impl FnMut() -> Result<(), String>,
    same: &impl Fn() -> bool,
) -> Result<(), String> {
    with_attachments(text, &[], |_| send(), same)
}

const DIB: u32 = 8;
fn image_blocks(shot: &images::Screenshot) -> Result<Vec<(u32, Block)>, String> {
    let (png, dib) = shot.clipboard_bytes()?;
    let format = unsafe { RegisterClipboardFormatW(windows_sys::core::w!("PNG")) };
    if format == 0 {
        return Err(FAILED.into());
    }
    Ok(vec![(format, Block::new(&png)?), (DIB, Block::new(&dib)?)])
}

// The caller holds OpenClipboard. Install the delayed renderer before releasing
// the lock, so a fast reader cannot get ahead of our ownership/sequence check.
fn offer(
    w: HWND,
    target: Option<Target>,
    navigation: u64,
    blocks: Vec<(u32, Block)>,
) -> Result<(), String> {
    if unsafe { EmptyClipboard() } == 0 {
        return Err(FAILED.into());
    }
    for (format, _) in &blocks {
        unsafe {
            SetClipboardData(*format, null_mut());
        }
    }
    DATA.with(|c| {
        *c.borrow_mut() = Some(Render {
            blocks,
            read: None,
            sequence: unsafe { GetClipboardSequenceNumber() },
            target,
            navigation,
            owner: w,
        })
    });
    Ok(())
}

pub(super) fn with_attachments(
    text: &str,
    images: &[images::Screenshot],
    mut send: impl FnMut(usize) -> Result<(), String>,
    same: &impl Fn() -> bool,
) -> Result<(), String> {
    let w = Owner::new()?;
    let navigation = NAVIGATION.load(Ordering::SeqCst);
    let target = current_target();
    let current =
        || same() && target == current_target() && navigation == NAVIGATION.load(Ordering::SeqCst);
    let bytes: Vec<u8> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let first = vec![(TEXT, Block::new(&bytes)?)];
    let open = Open::acquire(w.0)?;
    let original = snapshot::Snapshot::capture()?;
    if !snapshot::can_retain(&original) {
        return Err(format!("Достигнут лимит временных копий. {PENDING}"));
    }
    // Allocate every return handle before taking ownership. The original bytes
    // survive even a partial SetClipboardData failure.
    let mut saved = original.prepare()?;
    if !current() {
        return Err(LOST.into());
    }
    offer(w.0, target, navigation, first)?;
    drop(open);
    // Keep one ownership interval. Never take the clipboard back from a new copy.
    // Index zero is the text. Subsequent pastes must not erase the trigger again.
    let mut dispatched = 0;
    let result = (|| -> Result<(), String> {
        for index in 0..=images.len() {
            if index > 0 {
                if !current() {
                    return Err(LOST.into());
                }
                let blocks = image_blocks(&images[index - 1])?;
                let _open = Open::acquire(w.0)?;
                if !owns_locked(w.0) {
                    return Err(CHANGED.into());
                }
                if !current() {
                    return Err(LOST.into());
                }
                offer(w.0, target, navigation, blocks)?;
            }
            if !owner_live(w.0)
                || unsafe { IsClipboardFormatAvailable(if index == 0 { TEXT } else { DIB }) } == 0
            {
                return Err(FAILED.into());
            }
            if !current() {
                return Err(LOST.into());
            }
            send(index)?;
            dispatched = index + 1;
            let start = Instant::now();
            loop {
                pump();
                if !owner_live(w.0) {
                    return Err(CHANGED.into());
                }
                if !current() {
                    return Err(LOST.into());
                }
                if let Some(at) = DATA.with(|c| c.borrow().as_ref().and_then(|r| r.read)) {
                    if at.elapsed() >= Duration::from_millis(350) {
                        break;
                    }
                } else if start.elapsed() > Duration::from_secs(3) {
                    return Err(if index == 0 {
                        "Редактор не запросил текст."
                    } else {
                        "Редактор не запросил изображение."
                    }
                    .into());
                }
                thread::sleep(Duration::from_millis(8));
            }
        }
        Ok(())
    })();
    let restored = restore(w.0, &mut saved).map_err(|e| {
        if e == CHANGED && unsafe { GetClipboardOwner() != w.0 } {
            return e;
        }
        snapshot::retain(original);
        format!("{e} {PENDING}")
    });
    let outcome = match (result, restored) {
        (Err(insert), Err(restore)) if insert != restore => Err(format!("{insert} {restore}")),
        (Err(e), _) | (_, Err(e)) => Err(e),
        _ => Ok(()),
    };
    outcome.map_err(|e|{
        if !images.is_empty() && dispatched>0 {
            format!("{e} Текст мог уже вставиться. Попыток вставить скриншоты: {} из {}. Проверьте черновик и добавьте недостающие картинки вручную из редактора правила.",dispatched-1,images.len())
        }else{e}
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let shot: images::Screenshot =
            serde_json::from_value(serde_json::json!(images::test_png())).unwrap();
        let mut readers = Vec::new();
        with_attachments(
            "draft",
            &[shot.clone(), shot],
            |index| {
                readers.push(thread::spawn(move || {
                    if index == 0 {
                        assert_eq!(get(), "draft");
                        return;
                    }
                    unsafe {
                        let _open = Open::acquire(null_mut()).unwrap();
                        let format = if index == 1 {
                            RegisterClipboardFormatW(windows_sys::core::w!("PNG"))
                        } else {
                            DIB
                        };
                        let h = GetClipboardData(format);
                        assert!(!h.is_null());
                        let ptr = GlobalLock(h);
                        assert!(!ptr.is_null());
                        let data = std::slice::from_raw_parts(ptr.cast::<u8>(), GlobalSize(h));
                        if index == 1 {
                            assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
                        } else {
                            assert_eq!(&data[40..44], &[77, 77, 77, 0]);
                        }
                        GlobalUnlock(h);
                    }
                }));
                Ok(())
            },
            &|| true,
        )
        .unwrap();
        for reader in readers {
            reader.join().unwrap();
        }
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
        let (_, dib) =
            serde_json::from_value::<images::Screenshot>(serde_json::json!(images::test_png()))
                .unwrap()
                .clipboard_bytes()
                .unwrap();
        for (f, data) in [
            (html, b"<b>test</b>\0".to_vec()),
            (15, fake::file_list()),
            (DIB, dib),
        ] {
            put(source.0, f, &data);
            assert!(with_text("test", || Err("blocked".into()), &|| true).is_err());
            let _open = Open::acquire(null_mut()).unwrap();
            let h = unsafe { GetClipboardData(f) };
            assert!(!h.is_null());
            unsafe {
                assert!(GlobalSize(h) >= data.len());
                let ptr = GlobalLock(h);
                assert!(!ptr.is_null());
                assert_eq!(
                    std::slice::from_raw_parts(ptr.cast::<u8>(), data.len()),
                    data
                );
                GlobalUnlock(h);
            }
        }
        let custom =
            unsafe { RegisterClipboardFormatW(windows_sys::core::w!("Unknown test format")) };
        put(source.0, custom, b"private");
        let seq = unsafe { GetClipboardSequenceNumber() };
        assert!(with_text("no", || panic!("must not inject"), &|| true).is_err());
        assert_eq!(unsafe { GetClipboardSequenceNumber() }, seq);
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
