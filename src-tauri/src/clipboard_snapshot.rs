//! Capture only self-contained Win32 clipboard formats. Never treat a GDI
//! handle, an OLE proxy, a virtual file stream or an unknown handle as HGLOBAL.
use super::*;

const BITMAP: u32 = 2;
const HDROP: u32 = 15;
const DIBV5: u32 = 17;
const LIMIT: usize = 256 * 1024 * 1024;
const MAX_FORMATS: usize = 128;
pub(crate) const PENDING: &str =
    "В главном окне восстановите прежний буфер или удалите его временную копию.";
pub(super) const UNSUPPORTED: &str =
    "Буфер содержит неподдерживаемый формат. Он оставлен без изменений.";
pub(super) struct Snapshot(Vec<(u32, Vec<u8>)>);

fn name(format: u32) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClipboardFormatNameW(format, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}
fn transferable(format: u32, formats: &[u32]) -> Result<bool, String> {
    match format {
        1 | 7 | TEXT | 16 | DIB | DIBV5 | HDROP => return Ok(true),
        // Windows synthesizes CF_BITMAP again from the saved packed DIB.
        BITMAP if formats.contains(&DIB) || formats.contains(&DIBV5) => return Ok(false),
        0xc000..=0xffff => (),
        _ => return Err(format!("{UNSUPPORTED} Код {format}.")),
    }
    let label = name(format);
    match label.to_ascii_lowercase().as_str() {
        "png"
        | "image/png"
        | "jfif"
        | "jpeg"
        | "image/jpeg"
        | "gif"
        | "image/gif"
        | "image/bmp"
        | "html format"
        | "text/html"
        | "text/plain"
        | "text/uri-list"
        | "rich text format"
        | "rich text format without objects"
        | "text/rtf"
        | "unicode rich text format"
        | "csv"
        | "uniformresourcelocator"
        | "uniformresourcelocatorw"
        | "web custom data"
        | "chromium web custom data"
        // Chromium stores source metadata alongside copied text and images.
        // Preserve the original bytes, including embedded NULs. Registered
        // format IDs vary between Windows sessions, so match only known names.
        | "chromium internal source rfh token"
        | "chromium internal source url"
        | "chromium web custom mime data format"
        | "webkit web custom data"
        | "webkit smart paste format"
        | "text/_moz_htmlcontext"
        | "text/_moz_htmlinfo"
        | "text/x-moz-url"
        | "chromium web custom mime data format map"
        | "canincludeinclipboardhistory"
        | "canuploadtocloudclipboard"
        | "excludeclipboardcontentfrommonitorprocessing"
        | "clipboard viewer ignore" => Ok(true),
        // These describe a real shell file selection. Never follow the paths.
        "preferred dropeffect"
        | "shell idlist array"
        | "shell object offsets"
        | "filename"
        | "filenamew"
        | "filenamemap"
        | "filenamemapw"
        | "dataobjectattributes"
        | "dataobjectattributesrequiringelevation"
        | "disabledragtext"
        | "iscomputingimage"
        | "file attributes array"
        | "shell object attributes"
        | "shell object attributes requiring elevation"
        | "asyncflag"
        | "inshelldragloop"
        | "dropdescription"
        | "isshowinglayered"
        | "isshowingtext"
        | "usingdefaultdragimage"
        | "dragimagebits"
            if formats.contains(&HDROP) =>
        {
            Ok(true)
        }
        // OLE's process-local transport handles must never be republished. The
        // transferable payload is materialized below before the owner changes.
        "dataobject" | "ole private data" | "ole private data 2"
            if formats
                .iter()
                .any(|f| matches!(*f, TEXT | 1 | DIB | DIBV5 | HDROP)) =>
        {
            Ok(false)
        }
        "dragwindow" if formats.contains(&HDROP) => Ok(false),
        _ => Err(format!(
            "{UNSUPPORTED} {} ({format}).",
            label
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect::<String>()
        )),
    }
}
pub(super) fn enumerate() -> Result<Vec<u32>, String> {
    let mut list = Vec::new();
    let mut f = 0;
    loop {
        unsafe {
            SetLastError(0);
            f = EnumClipboardFormats(f);
        }
        if f == 0 {
            return if unsafe { GetLastError() } == 0 {
                Ok(list)
            } else {
                Err(FAILED.into())
            };
        }
        if list.len() >= MAX_FORMATS || list.contains(&f) {
            return Err(UNSUPPORTED.into());
        }
        list.push(f);
    }
}
impl Snapshot {
    // Caller keeps OpenClipboard held through capture and the first offer.
    pub(super) fn capture() -> Result<Self, String> {
        let formats = enumerate()?;
        let mut bytes = 0usize;
        let mut saved = Vec::new();
        // Check the whole set before asking another application to materialize
        // delayed data. Unsupported companions must leave the clipboard alone.
        let mut selected = Vec::new();
        for &f in &formats {
            if transferable(f, &formats)? {
                selected.push(f);
            }
        }
        for f in selected {
            let h = unsafe { GetClipboardData(f) };
            if h.is_null() {
                return Err(format!(
                    "Не удалось прочитать формат {f}. Буфер не изменён."
                ));
            }
            let n = unsafe { GlobalSize(h) };
            if n == 0 {
                return Err(UNSUPPORTED.into());
            }
            bytes = bytes
                .checked_add(n)
                .filter(|n| *n <= LIMIT)
                .ok_or("Содержимое буфера превышает 256 МБ. Буфер не изменён.")?;
            let mut data = Vec::new();
            data.try_reserve_exact(n).map_err(|_| FAILED)?;
            unsafe {
                let p = GlobalLock(h);
                if p.is_null() {
                    return Err(FAILED.into());
                }
                data.extend_from_slice(std::slice::from_raw_parts(p.cast::<u8>(), n));
                GlobalUnlock(h);
            }
            saved.push((f, data));
        }
        // Delayed sources can change the format set while materializing a value.
        if formats != enumerate()? {
            return Err("Состав буфера изменился при чтении. Повторите вставку.".into());
        }
        // Restore privacy controls before the payload, keeping the relative
        // priority of the actual paste formats. A failed flag must stop publish.
        saved.sort_by_key(|(f, _)| {
            !(*f >= 0xc000
                && matches!(
                    name(*f).to_ascii_lowercase().as_str(),
                    "canincludeinclipboardhistory"
                        | "canuploadtocloudclipboard"
                        | "excludeclipboardcontentfrommonitorprocessing"
                        | "clipboard viewer ignore"
                ))
        });
        Ok(Self(saved))
    }
    pub(super) fn prepare(&self) -> Result<Vec<(u32, Block)>, String> {
        self.0
            .iter()
            .map(|(f, data)| Ok((*f, Block::new(data)?)))
            .collect()
    }
}

// Store only when Windows refused restoration. No disk, logs or WebView payload.
// Test clipboards are thread-local, including their recovery state.
#[cfg(not(test))]
static BACKUP: Mutex<Vec<Snapshot>> = Mutex::new(Vec::new());
fn pending<T>(action: impl FnOnce(&mut Vec<Snapshot>) -> T) -> T {
    #[cfg(test)]
    {
        thread_local! {static LOCAL:RefCell<Vec<Snapshot>>=const{RefCell::new(Vec::new())};}
        LOCAL.with(|s| action(&mut s.borrow_mut()))
    }
    #[cfg(not(test))]
    {
        action(&mut BACKUP.lock().unwrap_or_else(|e| e.into_inner()))
    }
}
pub(crate) fn has_backup() -> bool {
    count() != 0
}
pub(crate) fn count() -> usize {
    pending(|s| s.len())
}
// Reserve space before taking ownership. Never replace an unresolved copy.
// Insertion and explicit recovery are serialized by INSERT_LOCK.
pub(super) fn can_retain(next: &Snapshot) -> bool {
    pending(|s| {
        s.len() < 8
            && s.iter()
                .chain(std::iter::once(next))
                .flat_map(|v| v.0.iter())
                .map(|(_, b)| b.len())
                .sum::<usize>()
                <= LIMIT
    })
}
pub(super) fn retain(snapshot: Snapshot) {
    pending(|s| s.push(snapshot))
}
pub(crate) fn resolve(discard: bool) -> Result<(), String> {
    #[cfg(not(test))]
    let _serial = INSERT_LOCK.try_lock().map_err(|_| BUSY)?;
    // Avoid holding the recovery mutex while pumping window messages.
    let mut blocks = pending(|s| match (discard, s.first()) {
        (false, Some(snapshot)) => snapshot.prepare().map(Some),
        _ => Ok(None),
    })?;
    if let Some(ref mut blocks) = blocks {
        let w = Owner::new()?;
        let _open = Open::acquire(w.0)?;
        publish_saved(blocks)?;
    }
    pending(|s| {
        if !s.is_empty() {
            s.remove(0);
        }
    });
    Ok(())
}
