//! In-memory Win32 clipboard for tests. Memory handles and WM_RENDERFORMAT
//! are real. Native forwarding is enabled only in the isolated child process.
#![allow(non_snake_case)]
use super::*;
use std::sync::atomic::AtomicBool;
pub(super) static NATIVE: AtomicBool = AtomicBool::new(false);
#[derive(Default)]
struct Fake {
    owner: HWND,
    opened: HWND,
    busy: bool,
    sequence: u32,
    formats: BTreeMap<u32, HGLOBAL>,
    request: Option<Instant>,
    received: String,
    deny_restore: bool,
}
use std::collections::BTreeMap;
thread_local! {static CLIP:RefCell<Fake>=RefCell::new(Fake::default());}
fn edit<T>(f: impl FnOnce(&mut Fake) -> T) -> T {
    CLIP.with(|c| f(&mut c.borrow_mut()))
}
macro_rules! api{
 ($name:ident($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 pub(super) unsafe fn $name($($arg:$ty),*)->$ret{
 if NATIVE.load(Ordering::SeqCst){return os::$name($($arg),*)}
 $body
 }
 }
}
api!(OpenClipboard(w:HWND)->i32,edit(|c|{if c.busy{return 0}c.opened=w;1}));
api!(CloseClipboard()->i32,edit(|c|{c.opened=null_mut();1}));
api!(GetClipboardOwner()->HWND,edit(|c|c.owner));
api!(GetOpenClipboardWindow()->HWND,edit(|c|c.opened));
api!(GetClipboardSequenceNumber()->u32,edit(|c|c.sequence));
api!(EmptyClipboard()->i32,edit(|c|{
 if c.deny_restore{return 0}
 for (_,h) in std::mem::take(&mut c.formats){if !h.is_null(){GlobalFree(h);}}
 c.owner=c.opened;c.sequence+=1;1
}));
api!(SetClipboardData(f:u32,h:HANDLE)->HANDLE,edit(|c|{c.formats.insert(f,h);c.sequence+=1;h}));
api!(GetClipboardData(f:u32)->HANDLE,edit(|c|c.formats.get(&f).copied().unwrap_or(null_mut())));
api!(IsClipboardFormatAvailable(f:u32)->i32,edit(|c|i32::from(c.formats.contains_key(&f))));
api!(EnumClipboardFormats(f:u32)->u32,{let n=edit(|c|c.formats.keys().find(|k|**k>f).copied().unwrap_or(0));SetLastError(0);n});
pub(super) unsafe fn RegisterClipboardFormatW(name: *const u16) -> u32 {
    assert!(NATIVE.load(Ordering::SeqCst));
    os::RegisterClipboardFormatW(name)
}
pub(super) fn tick() {
    if NATIVE.load(Ordering::SeqCst) {
        return;
    }
    let owner = edit(|c| {
        if c.request.is_some_and(|at| Instant::now() >= at) {
            c.request = None;
            Some(c.owner)
        } else {
            None
        }
    });
    if let Some(w) = owner {
        unsafe {
            SendMessageW(w, WM_RENDERFORMAT, TEXT as usize, 0);
        }
        let text = read();
        edit(|c| c.received = text);
    }
}
fn read() -> String {
    unsafe { decode_text(GetClipboardData(TEXT)).unwrap() }
}
fn seed(f: u32, s: &str) {
    let bytes: Vec<_> = s
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let _open = Open::acquire(null_mut()).unwrap();
    assert_ne!(unsafe { EmptyClipboard() }, 0);
    assert!(Block::new(&bytes).unwrap().publish(f));
}
#[test]
fn slow_request_restores_original() {
    seed(TEXT, "исходный 🙂");
    with_text(
        "раз\nдва",
        || {
            edit(|c| c.request = Some(Instant::now() + Duration::from_millis(650)));
            Ok(())
        },
        &|| true,
    )
    .unwrap();
    assert_eq!(edit(|c| c.received.clone()), "раз\r\nдва");
    assert_eq!(read(), "исходный 🙂");
}
#[test]
fn new_copy_wins() {
    seed(TEXT, "old");
    assert_eq!(
        with_text(
            "answer",
            || {
                seed(TEXT, "new");
                Ok(())
            },
            &|| true
        ),
        Err(CHANGED.into())
    );
    assert_eq!(read(), "new");
}
#[test]
fn busy_or_rich_never_injects() {
    for f in [8, 15, 0xc001] {
        seed(f, "fixture");
        let seq = edit(|c| c.sequence);
        assert_eq!(
            with_text("x", || panic!("input"), &|| true),
            Err(RICH.into())
        );
        assert_eq!(edit(|c| c.sequence), seq);
    }
    edit(|c| c.busy = true);
    assert_eq!(
        with_text("x", || panic!("input"), &|| true),
        Err(BUSY.into())
    );
}
#[test]
fn input_failure_restores_text() {
    seed(TEXT, "old");
    assert!(with_text("answer", || Err("blocked".into()), &|| true).is_err());
    assert_eq!(read(), "old");
}
#[test]
fn restore_failure_keeps_manual_copy() {
    seed(TEXT, "old");
    assert!(with_text(
        "answer",
        || {
            edit(|c| c.deny_restore = true);
            Err("blocked".into())
        },
        &|| true
    )
    .is_err());
    assert_eq!(take_recovery().as_deref(), Some("old"));
}
#[test]
fn timeout_restores_without_reporting_success() {
    seed(TEXT, "old");
    assert!(with_text("answer", || Ok(()), &|| true).is_err());
    assert_eq!(read(), "old");
}

#[test]
fn stale_browser_request_cannot_read_the_reply() {
    seed(TEXT, "old");
    with_text(
        "private reply",
        || {
            // Simulate a click after key dispatch without changing other parallel tests.
            let w = DATA.with(|c| {
                let mut slot = c.borrow_mut();
                let r = slot.as_mut().unwrap();
                r.navigation = r.navigation.wrapping_sub(1);
                r.owner
            });
            unsafe {
                SendMessageW(w, WM_RENDERFORMAT, TEXT as usize, 0);
            }
            assert!(DATA.with(|c| c.borrow().as_ref().unwrap().read.is_none()));
            Err(LOST.into())
        },
        &|| true,
    )
    .unwrap_err();
    assert_eq!(read(), "old");
}
