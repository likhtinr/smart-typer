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
    reject: Option<u32>,
    synthesize_on_close: bool,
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
api!(CloseClipboard()->i32,edit(|c|{c.opened=null_mut();if c.synthesize_on_close{c.sequence+=1;}1}));
api!(GetClipboardOwner()->HWND,edit(|c|c.owner));
api!(GetOpenClipboardWindow()->HWND,edit(|c|c.opened));
api!(GetClipboardSequenceNumber()->u32,edit(|c|c.sequence));
api!(EmptyClipboard()->i32,edit(|c|{
 if c.deny_restore{return 0}
 for (_,h) in std::mem::take(&mut c.formats){if !h.is_null(){GlobalFree(h);}}
 c.owner=c.opened;c.sequence+=1;1
}));
api!(SetClipboardData(f:u32,h:HANDLE)->HANDLE,edit(|c|{if c.reject==Some(f){return null_mut()} c.formats.insert(f,h);c.sequence+=1;h}));
api!(GetClipboardData(f:u32)->HANDLE,edit(|c|c.formats.get(&f).copied().unwrap_or(null_mut())));
api!(IsClipboardFormatAvailable(f:u32)->i32,edit(|c|i32::from(c.formats.contains_key(&f))));
api!(EnumClipboardFormats(f:u32)->u32,{let n=edit(|c|c.formats.keys().find(|k|**k>f).copied().unwrap_or(0));SetLastError(0);n});
pub(super) unsafe fn RegisterClipboardFormatW(name: *const u16) -> u32 {
    if !NATIVE.load(Ordering::SeqCst) {
        return 0xc123;
    }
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
fn busy_or_unknown_never_injects() {
    for f in [2, 3, 14, 0xc001] {
        seed(f, "fixture");
        let seq = edit(|c| c.sequence);
        assert!(with_text("x", || panic!("input"), &|| true)
            .unwrap_err()
            .contains(snapshot::UNSUPPORTED));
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
    assert!(has_backup());
    edit(|c| c.deny_restore = false);
    resolve(false).unwrap();
    assert_eq!(read(), "old");
    assert!(!has_backup());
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

fn shot() -> images::Screenshot {
    serde_json::from_value(serde_json::json!(images::test_png())).unwrap()
}
fn render(format: u32) {
    let owner = edit(|c| c.owner);
    unsafe {
        SendMessageW(owner, WM_RENDERFORMAT, format as usize, 0);
    }
}
#[test]
fn text_then_two_images_restore_original() {
    seed(TEXT, "before");
    let mut order = vec![];
    with_attachments(
        "first\nsecond",
        &[shot(), shot()],
        |i| {
            order.push(i);
            if i == 0 {
                render(TEXT);
                assert_eq!(read(), "first\r\nsecond");
            } else {
                assert_eq!(unsafe { IsClipboardFormatAvailable(TEXT) }, 0);
                let format = if i == 1 { 0xc123 } else { DIB };
                render(format);
                let h = unsafe { GetClipboardData(format) };
                assert!(!h.is_null());
                unsafe {
                    let ptr = GlobalLock(h);
                    assert!(!ptr.is_null());
                    let data = std::slice::from_raw_parts(ptr.cast::<u8>(), GlobalSize(h));
                    if i == 1 {
                        assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
                    } else {
                        assert_eq!(&data[40..44], &[77, 77, 77, 0]);
                    }
                    GlobalUnlock(h);
                }
            }
            Ok(())
        },
        &|| true,
    )
    .unwrap();
    assert_eq!(order, vec![0, 1, 2]);
    assert_eq!(read(), "before");
}
#[test]
fn changed_destination_stops_remaining_images() {
    seed(TEXT, "before");
    let focus = std::cell::Cell::new(true);
    let mut steps = vec![];
    let result = with_attachments(
        "draft",
        &[shot(), shot()],
        |i| {
            steps.push(i);
            if i == 0 {
                render(TEXT)
            } else {
                focus.set(false)
            }
            Ok(())
        },
        &|| focus.get(),
    );
    assert!(result.unwrap_err().contains(LOST));
    assert_eq!(steps, vec![0, 1]);
    assert_eq!(read(), "before");
}
#[test]
fn new_copy_during_image_is_never_overwritten() {
    seed(TEXT, "before");
    let result = with_attachments(
        "draft",
        &[shot(), shot()],
        |i| {
            match i {
                0 => render(TEXT),
                1 => seed(TEXT, "new"),
                _ => panic!("extra paste"),
            }
            Ok(())
        },
        &|| true,
    );
    assert!(result.unwrap_err().contains(CHANGED));
    assert_eq!(read(), "new");
}
#[test]
fn unsupported_image_stops_without_another_paste() {
    seed(TEXT, "before");
    let result = with_attachments(
        "draft",
        &[shot(), shot()],
        |i| {
            match i {
                0 => render(TEXT),
                1 => (),
                _ => panic!("extra paste"),
            }
            Ok(())
        },
        &|| true,
    );
    assert!(result.unwrap_err().contains("не запросил изображение"));
    assert_eq!(read(), "before");
}

pub(super) unsafe fn GetClipboardFormatNameW(format: u32, out: *mut u16, len: i32) -> i32 {
    if NATIVE.load(Ordering::SeqCst) {
        return os::GetClipboardFormatNameW(format, out, len);
    }
    let name = match format {
        0xc123 => "PNG",
        0xc124 => "HTML Format",
        0xc125 => "Rich Text Format",
        0xc126 => "Preferred DropEffect",
        0xc127 => "Shell IDList Array",
        0xc128 => "Ole Private Data",
        0xc129 => "DataObject",
        0xc130 => "CanUploadToCloudClipboard",
        0xc131 => "FileContents",
        49700 | 0xd000 => "Chromium internal source RFH token",
        0xd001 => "Chromium internal source URL",
        0xd002 => "Chromium Web Custom MIME Data Format",
        0xd003 => "Chromium internal unknown format",
        _ => "Unknown test format",
    };
    let units: Vec<_> = name.encode_utf16().take(len as usize - 1).collect();
    std::ptr::copy_nonoverlapping(units.as_ptr(), out, units.len());
    units.len() as i32
}
pub(super) fn file_list() -> Vec<u8> {
    let mut list = vec![0; 20];
    list[0] = 20;
    list[16] = 1;
    list.extend(
        "C:\\тест 1.txt\0D:\\second.png\0\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    list
}
fn add(f: u32, b: &[u8]) {
    let _open = Open::acquire(null_mut()).unwrap();
    assert!(Block::new(b).unwrap().publish(f));
}
fn expect(f: u32, expected: &[u8]) {
    unsafe {
        let h = GetClipboardData(f);
        assert!(!h.is_null(), "missing format {f}");
        assert!(GlobalSize(h) >= expected.len());
        let p = GlobalLock(h);
        assert!(!p.is_null());
        let bytes = std::slice::from_raw_parts(p.cast::<u8>(), expected.len());
        assert_eq!(bytes, expected);
        GlobalUnlock(h);
    }
}
#[test]
fn chromium_source_metadata_survives_text_and_image_replacement() {
    let token = [0, 0xff, 0x80, 1, 0, 2, 0, 3, 4, 5, 6, 7, 8, 9, 10, 11];
    let url = b"https://example.org/article\0";
    let html = b"Version:1.0\r\n<b>original</b>\0";
    let (png, _) = shot().clipboard_bytes().unwrap();
    for token_format in [49700, 0xd000] {
        seed(TEXT, "original");
        add(token_format, &token);
        add(0xd001, url);
        add(0xd002, &[0, 1, 0, 255]);
        add(0xc124, html);
        add(0xc123, &png);
        with_attachments(
            "reply",
            &[shot()],
            |index| {
                // Metadata belongs only to the original clipboard, never the reply.
                assert_eq!(unsafe { IsClipboardFormatAvailable(token_format) }, 0);
                assert_eq!(unsafe { IsClipboardFormatAvailable(0xd001) }, 0);
                render(if index == 0 { TEXT } else { DIB });
                Ok(())
            },
            &|| true,
        )
        .unwrap();
        assert_eq!(read(), "original");
        expect(token_format, &token);
        expect(0xd001, url);
        expect(0xd002, &[0, 1, 0, 255]);
        expect(0xc124, html);
        expect(0xc123, &png);
    }
}
#[test]
fn unknown_chromium_companion_still_blocks_before_overwrite() {
    seed(TEXT, "original");
    add(49700, &[1, 0, 2]);
    add(0xd003, b"unknown");
    let before = edit(|c| c.sequence);
    let error = with_text("reply", || panic!("must not inject"), &|| true).unwrap_err();
    assert!(error.contains("Chromium internal unknown format"));
    assert_eq!(before, edit(|c| c.sequence));
    expect(49700, &[1, 0, 2]);
    assert_eq!(read(), "original");
}
#[test]
fn restores_html_rtf_plain_text_and_privacy_flag() {
    seed(TEXT, "исходный");
    add(0xc124, b"Version:1.0\r\n<b>test</b>\0");
    add(0xc125, br"{\rtf1\b test}");
    add(0xc130, &0u32.to_le_bytes());
    with_text(
        "temporary",
        || {
            render(TEXT);
            Ok(())
        },
        &|| true,
    )
    .unwrap();
    assert_eq!(read(), "исходный");
    expect(0xc124, b"Version:1.0\r\n<b>test</b>\0");
    expect(0xc125, br"{\rtf1\b test}");
    expect(0xc130, &0u32.to_le_bytes());
}
#[test]
fn restores_image_after_pasting_different_content() {
    let (png, dib) = shot().clipboard_bytes().unwrap();
    add(8, &dib);
    add(0xc123, &png);
    // CF_BITMAP is synthesized by Windows. Its handle is never read as HGLOBAL.
    add(2, b"opaque handle");
    with_attachments(
        "answer",
        &[shot()],
        |i| {
            render(if i == 0 { TEXT } else { DIB });
            Ok(())
        },
        &|| true,
    )
    .unwrap();
    expect(8, &dib);
    expect(0xc123, &png);
}
#[test]
fn restores_file_list_shell_data_and_copy_or_cut_effect() {
    for effect in [1u32, 2] {
        seed(TEXT, "before");
        add(15, &file_list());
        add(0xc126, &effect.to_le_bytes());
        add(0xc127, b"shell ids");
        add(0xc128, b"old process proxy");
        add(0xc129, b"old object");
        assert!(with_text("tmp", || Err("cancel".into()), &|| true).is_err());
        expect(15, &file_list());
        expect(0xc126, &effect.to_le_bytes());
        expect(0xc127, b"shell ids");
        assert_eq!(unsafe { IsClipboardFormatAvailable(0xc129) }, 0);
    }
}
#[test]
fn unknown_companion_or_virtual_file_leaves_all_formats_intact() {
    for format in [0xc001, 0xc131] {
        seed(TEXT, "original");
        add(15, &file_list());
        add(format, b"opaque");
        let before = edit(|c| c.sequence);
        assert!(with_text("tmp", || panic!("must not inject"), &|| true).is_err());
        assert_eq!(before, edit(|c| c.sequence));
        expect(format, b"opaque");
        expect(15, &file_list());
    }
}
#[test]
fn partial_restore_can_be_retried_without_losing_any_format() {
    seed(TEXT, "original");
    add(0xc124, b"<b>original</b>");
    assert!(with_text(
        "tmp",
        || {
            edit(|c| c.reject = Some(0xc124));
            Err("cancel".into())
        },
        &|| true
    )
    .is_err());
    assert!(has_backup());
    assert!(resolve(false).is_err());
    assert!(has_backup());
    // An older pending backup must not disable later shortcuts.
    seed(TEXT, "next");
    with_text(
        "tmp",
        || {
            render(TEXT);
            Ok(())
        },
        &|| true,
    )
    .unwrap();
    assert_eq!(read(), "next");
    assert_eq!(count(), 1);
    edit(|c| c.reject = None);
    resolve(false).unwrap();
    assert!(!has_backup());
    assert_eq!(read(), "original");
    expect(0xc124, b"<b>original</b>");
}
#[test]
fn dismiss_backup_does_not_overwrite_new_clipboard() {
    add(15, &file_list());
    assert!(with_text(
        "tmp",
        || {
            edit(|c| c.deny_restore = true);
            Err("cancel".into())
        },
        &|| true
    )
    .is_err());
    edit(|c| c.deny_restore = false);
    seed(TEXT, "new");
    resolve(true).unwrap();
    assert!(!has_backup());
    assert_eq!(read(), "new");
}
#[test]
fn rejected_privacy_flag_never_publishes_the_original_payload() {
    seed(TEXT, "original");
    add(0xc130, &0u32.to_le_bytes());
    assert!(with_text(
        "tmp",
        || {
            edit(|c| c.reject = Some(0xc130));
            Err("cancel".into())
        },
        &|| true
    )
    .is_err());
    assert_eq!(unsafe { IsClipboardFormatAvailable(TEXT) }, 0);
    assert!(has_backup());
    edit(|c| c.reject = None);
    resolve(false).unwrap();
    assert_eq!(read(), "original");
    expect(0xc130, &0u32.to_le_bytes());
}

#[test]
fn thx_inserts_text_and_image_despite_windows_sequence_changes_and_an_old_backup() {
    // Exercise the real key batches, keyboard observer, delayed renderer and
    // restoration. Only the OS clipboard and the destination editor are fake.
    seed(TEXT, "older copy");
    snapshot::retain(snapshot::Snapshot::capture().unwrap());
    seed(TEXT, "browser text");
    add(49700, &[0, 1, 2, 3]);
    edit(|c| c.synthesize_on_close = true);
    let mut draft = String::from("!thx");
    let mut attachments = 0;
    let mut pastes = 0;
    insert_with(
        "Спасибо!",
        4,
        0,
        &[shot()],
        || true,
        || true,
        || 0,
        || true,
        |events, valid| {
            assert!(valid());
            for event in events {
                let key = unsafe { event.Anonymous.ki };
                if key.dwFlags & KEYEVENTF_KEYUP != 0 {
                    continue;
                }
                let observed = match key.wVk {
                    VK_BACK => {
                        draft.pop();
                        RdevKey::Backspace
                    }
                    VK_CONTROL => RdevKey::ControlLeft,
                    86 => RdevKey::KeyV,
                    other => panic!("unexpected key {other}"),
                };
                assert!(observe(&EventType::KeyPress(observed)));
            }
            if pastes == 0 {
                render(TEXT);
                draft.push_str(&read());
            } else {
                render(DIB);
                assert!(!unsafe { GetClipboardData(DIB) }.is_null());
                attachments += 1;
            }
            // Some readers cause additional conversions after WM_RENDERFORMAT.
            edit(|c| c.sequence += 1);
            pastes += 1;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(draft, "Спасибо!");
    assert_eq!((pastes, attachments), (2, 1));
    assert_eq!(read(), "browser text");
    expect(49700, &[0, 1, 2, 3]);
    assert_eq!(count(), 1);
    resolve(false).unwrap();
    assert_eq!(read(), "older copy");
}
#[test]
fn unexpected_extra_format_is_not_overwritten_on_sequence_drift() {
    seed(TEXT, "before");
    let result = with_text(
        "tmp",
        || {
            add(0xc001, b"foreign");
            Err("cancel".into())
        },
        &|| true,
    );
    assert!(result.is_err());
    expect(0xc001, b"foreign");
    assert!(has_backup());
    resolve(true).unwrap();
}
#[test]
fn unresolved_copies_are_recovered_in_order() {
    for s in ["one", "two"] {
        seed(TEXT, s);
        assert!(with_text(
            "tmp",
            || {
                edit(|c| c.deny_restore = true);
                Err("cancel".into())
            },
            &|| true
        )
        .is_err());
        edit(|c| c.deny_restore = false);
    }
    assert_eq!(count(), 2);
    resolve(false).unwrap();
    assert_eq!(read(), "one");
    resolve(false).unwrap();
    assert_eq!(read(), "two");
    assert_eq!(count(), 0);
}
