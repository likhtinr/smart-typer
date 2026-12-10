//! All calls are serialized by the application's Disk mutex. Keyboard matching
//! uses a separate, short-lived memory lock and never waits on file I/O.
use super::{random_uuid_v4, Folder, ShortcutRule, UsageStats, UserVar};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
pub type Result<T> = std::result::Result<T, String>;
pub const RULES: &str = "shortcuts.json";
pub const FOLDERS: &str = "folders.json";
pub const VARS: &str = "variables.json";
pub const COUNTERS: &str = "counters.json";
pub const STATS: &str = "stats.json";
const FILES: [&str; 5] = [RULES, FOLDERS, VARS, COUNTERS, STATS];
const JOURNAL: &str = ".pending-transaction.json";
type Files = BTreeMap<String, String>;
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Library {
    pub rules: Vec<ShortcutRule>,
    pub folders: Vec<Folder>,
    pub variables: Vec<UserVar>,
}
pub struct Loaded {
    pub library: Library,
    pub counters: HashMap<String, u64>,
    pub stats: UsageStats,
}
#[derive(Default)]
pub struct Disk {
    pub dir: PathBuf,
    pub ready: bool,
    pub first_run: bool,
    pub notices: Vec<String>,
    pub stats_dirty: bool,
    pub closing: bool,
    pub active: usize,
    files: Files,
    #[cfg(test)]
    pub fail_after: Option<usize>,
}
fn err(p: &Path, e: impl std::fmt::Display) -> String {
    format!("{} — {}", p.display(), e)
}
fn read(p: &Path) -> Result<Option<Vec<u8>>> {
    for i in 0..3 {
        match fs::read(p) {
            Ok(v) => return Ok(Some(v)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) if i < 2 => thread::sleep(Duration::from_millis(70)),
            Err(e) => return Err(err(p, e)),
        }
    }
    unreachable!()
}
pub fn encode(v: &impl Serialize) -> Result<String> {
    serde_json::to_string_pretty(v).map_err(|e| e.to_string())
}
fn decode<T: serde::de::DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}
fn valid(name: &str, bytes: &[u8]) -> Result<String> {
    let s = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    match name {
        RULES => {
            super::images::check_total(&decode::<Vec<ShortcutRule>>(s)?)?;
        }
        FOLDERS => {
            decode::<Vec<Folder>>(s)?;
        }
        VARS => {
            decode::<Vec<UserVar>>(s)?;
        }
        COUNTERS => {
            decode::<HashMap<String, u64>>(s)?;
        }
        STATS => {
            decode::<UsageStats>(s)?;
        }
        _ => return Err(format!("Неизвестный файл {name}")),
    }
    Ok(s.into())
}
fn stamp() -> String {
    format!(
        "{}-{}",
        Local::now().format("%Y%m%d-%H%M%S-%6f"),
        random_uuid_v4()
    )
}
pub fn atomic(p: &Path, bytes: &[u8]) -> Result<()> {
    write_via(
        p,
        bytes,
        p.with_file_name(format!(".{}.tmp", random_uuid_v4())),
    )
}
fn write_via(p: &Path, bytes: &[u8], tmp: PathBuf) -> Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| err(&tmp, e))?;
    let result = (|| -> io::Result<()> {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if fs::read(&tmp)? != bytes {
            return Err(io::Error::other("Проверка записи не пройдена"));
        }
        fs::rename(&tmp, p)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| err(p, e))
}
fn remove(p: &Path) -> Result<()> {
    fs::remove_file(p).map_err(|e| err(p, e))
}
fn verify_set(files: &Files) -> Result<()> {
    if files.len() != FILES.len() {
        return Err("Неполный снимок".into());
    }
    for (n, s) in files {
        valid(n, s.as_bytes())?;
    }
    Ok(())
}
fn parse_set(raw: &[u8]) -> Result<Files> {
    let files: Files = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    verify_set(&files)?;
    Ok(files)
}
impl Disk {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            ..Default::default()
        }
    }
    pub fn writable(&self) -> Result<()> {
        if self.closing {
            return Err("Идёт выход из приложения".into());
        }
        if !self.ready {
            return Err("Запись заблокирована. Проверьте базу и повторите загрузку.".into());
        }
        Ok(())
    }
    fn preserve(&self, p: &Path, b: &[u8]) -> Result<PathBuf> {
        // Repeated startup attempts must not duplicate the same damaged data.
        let prefix = format!("{}.damaged-", p.file_name().unwrap().to_string_lossy());
        for entry in fs::read_dir(&self.dir).map_err(|e| err(&self.dir, e))? {
            let item = entry.map_err(|e| err(&self.dir, e))?;
            if item.file_name().to_string_lossy().starts_with(&prefix)
                && fs::read(item.path()).ok().as_deref() == Some(b)
            {
                return Ok(item.path());
            }
        }
        let copy = p.with_file_name(format!(
            "{}.damaged-{}",
            p.file_name().unwrap().to_string_lossy(),
            stamp()
        ));
        atomic(&copy, b)?;
        Ok(copy)
    }
    fn load_one(&mut self, n: &str, established: bool) -> Result<String> {
        let p = self.dir.join(n);
        let b = self.dir.join(format!("{n}.bak"));
        let raw = read(&p)?;
        if let Some(s) = raw.as_ref().and_then(|v| valid(n, v).ok()) {
            // Never rotate a good backup just because the user launched the app.
            match read(&b)? {
                None => atomic(&b, s.as_bytes())?,
                Some(v) if valid(n, &v).is_err() => {
                    let copy = self.preserve(&b, &v)?;
                    atomic(&b, s.as_bytes())?;
                    self.notices.push(format!(
                        "Исправлена резервная копия {n}. Повреждённая версия сохранена в {}",
                        copy.display()
                    ));
                }
                _ => {}
            }
            return Ok(s);
        }
        let backup = read(&b)?;
        if raw.is_none() && backup.is_none() && !established {
            let s = match n {
                STATS => encode(&UsageStats::default())?,
                COUNTERS => "{}".into(),
                _ => "[]".into(),
            };
            atomic(&p, s.as_bytes())?;
            atomic(&b, s.as_bytes())?;
            return Ok(s);
        }
        let Some(s) = backup.as_ref().and_then(|v| valid(n, v).ok()) else {
            for (path, data) in [(&p, raw.as_ref()), (&b, backup.as_ref())] {
                if let Some(bytes) = data {
                    self.preserve(path, bytes)?;
                }
            }
            return Err(format!("Не удалось прочитать {} и его .bak. Оригиналы сохранены. Проверьте права или восстановите снимок из backups.",p.display()));
        };
        let extra = if let Some(v) = raw {
            format!(
                " Повреждённый файл сохранён в {}",
                self.preserve(&p, &v)?.display()
            )
        } else {
            String::new()
        };
        atomic(&p, s.as_bytes())?;
        self.notices.push(format!(
            "{n} восстановлен из .bak. Проверьте последние изменения.{extra}"
        ));
        Ok(s)
    }
    // A journal exists only while a multi-file change is uncommitted. Replay
    // before exposing any records. Replaying a second time is safe after a crash.
    fn rollback(&mut self) -> Result<bool> {
        let j = self.dir.join(JOURNAL);
        let Some(raw) = read(&j)? else {
            return Ok(false);
        };
        let old = parse_set(&raw).map_err(|e| err(&j, e))?;
        for (n, s) in &old {
            let p = self.dir.join(n);
            if read(&p)?.as_deref() != Some(s.as_bytes()) {
                atomic(&p, s.as_bytes())?;
            }
        }
        remove(&j)?;
        self.files = old;
        Ok(true)
    }
    pub fn open(&mut self) -> Result<Loaded> {
        self.ready = false;
        fs::create_dir_all(&self.dir).map_err(|e| err(&self.dir, e))?;
        if self.rollback()? {
            self.notices
                .push("Отменена незавершённая запись. Восстановлены предыдущие данные.".into())
        }
        let marker = self.dir.join(".storage-v1");
        let established = read(&marker)?.is_some();
        self.first_run = !established
            && read(&self.dir.join(RULES))?.is_none()
            && read(&self.dir.join("shortcuts.json.bak"))?.is_none();
        if self.first_run
            && (self.dir.join(STATS).exists()
                || self.dir.join(FOLDERS).exists()
                || self.dir.join("backups").exists())
        {
            return Err("В существующем профиле отсутствуют shortcuts.json и резервная копия. Запись заблокирована.".into());
        }
        let mut files = Files::new();
        for n in FILES {
            files.insert(n.into(), self.load_one(n, established)?);
        }
        self.files = files;
        self.snapshot("daily")?;
        if !established {
            atomic(&marker, b"1")?;
        }
        let loaded = Loaded {
            library: Library {
                rules: decode(&self.files[RULES])?,
                folders: decode(&self.files[FOLDERS])?,
                variables: decode(&self.files[VARS])?,
            },
            counters: decode(&self.files[COUNTERS])?,
            stats: decode(&self.files[STATS])?,
        };
        self.ready = true;
        Ok(loaded)
    }
    fn verify_current(&self) -> Result<()> {
        for (name, old) in &self.files {
            let p = self.dir.join(name);
            if read(&p)?.as_deref() != Some(old.as_bytes()) {
                return Err(err(&p, "База изменилась вне приложения"));
            }
        }
        Ok(())
    }
    pub fn snapshot(&mut self, kind: &str) -> Result<PathBuf> {
        verify_set(&self.files)?;
        self.verify_current()?;
        let dir = self.dir.join("backups");
        fs::create_dir_all(&dir).map_err(|e| err(&dir, e))?;
        let daily = kind == "daily";
        let label = if daily {
            Local::now().format("%Y%m%d").to_string()
        } else {
            stamp()
        };
        let p = dir.join(format!("{kind}-{label}.json"));
        if daily {
            if let Some(v) = read(&p)? {
                if parse_set(&v).is_ok() {
                    return Ok(p);
                }
                self.preserve(&p, &v)?;
            }
        }
        let bytes = encode(&self.files)?;
        atomic(&p, bytes.as_bytes())?;
        if parse_set(&fs::read(&p).map_err(|e| err(&p, e))?)? != self.files {
            return Err(err(&p, "Не удалось проверить снимок"));
        }
        let mut list = Vec::new();
        for item in fs::read_dir(&dir).map_err(|e| err(&dir, e))? {
            let path = item.map_err(|e| err(&dir, e))?.path();
            let name = path.file_name().unwrap().to_string_lossy();
            let Some(tag) = name
                .strip_prefix(&format!("{kind}-"))
                .and_then(|s| s.strip_suffix(".json"))
            else {
                continue;
            };
            if !(if daily {
                tag.len() == 8 && tag.bytes().all(|c| c.is_ascii_digit())
            } else {
                tag.len() == 59 && tag.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
            }) {
                continue;
            }
            if path != p && fs::read(&path).ok().is_some_and(|v| parse_set(&v).is_ok()) {
                list.push(path)
            }
        }
        list.sort();
        let count = list.len().saturating_sub(if daily { 13 } else { 4 });
        for old in list.into_iter().take(count) {
            if let Err(e) = remove(&old) {
                self.notices.push(e)
            }
        }
        Ok(p)
    }
    pub fn commit(&mut self, updates: &[(&str, String)]) -> Result<()> {
        self.writable()?;
        let mut changed = Vec::new();
        for &(n, ref s) in updates {
            valid(n, s.as_bytes())?;
            let p = self.dir.join(n);
            if read(&p)?.as_deref() != Some(self.files[n].as_bytes()) {
                return Err(err(&p,"Файл изменился вне приложения. Запись отменена. Сохраните правки отдельно и перезапустите программу."));
            }
            if &self.files[n] != s {
                changed.push((n, s));
            }
        }
        if changed.is_empty() {
            return Ok(());
        }
        let multi = changed.len() > 1;
        if multi {
            self.verify_current()?;
        }
        // Backups always come from validated, committed data.
        for (n, _) in &changed {
            atomic(
                &self.dir.join(format!("{n}.bak")),
                self.files[*n].as_bytes(),
            )?;
        }
        let j = self.dir.join(JOURNAL);
        if multi {
            atomic(&j, encode(&self.files)?.as_bytes())?;
        }
        let result = (|| -> Result<()> {
            for (_idx, (n, s)) in changed.iter().enumerate() {
                #[cfg(test)]
                if self.fail_after == Some(_idx) {
                    return Err("simulated write failure".into());
                }
                atomic(&self.dir.join(n), s.as_bytes())?;
            }
            if multi {
                remove(&j)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            if multi {
                if let Err(recovery) = self.rollback() {
                    self.ready = false;
                    return Err(format!("{e}. Не удалось отменить запись: {recovery}. Закройте приложение и восстановите доступ к файлам."));
                }
            }
            return Err(e);
        }
        for (n, s) in changed {
            self.files.insert(n.into(), s.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("shustropis-test-{}", random_uuid_v4()));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn db(&self) -> Disk {
            Disk::new(self.0.clone())
        }
        fn file(&self, n: &str) -> PathBuf {
            self.0.join(n)
        }
        fn bytes(&self, n: &str) -> Vec<u8> {
            fs::read(self.file(n)).unwrap()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    const ONE: &str =
        r#"[{"id":"test","trigger":"x","description":"demo","contents":["ok"],"activation":"!"}]"#;
    const F: &str = r#"[{"id":"1","name":"demo"}]"#;
    #[test]
    fn first_run_then_normal_open_does_not_rotate() {
        let t = Temp::new();
        let mut d = t.db();
        d.open().unwrap();
        assert!(d.first_run);
        d.commit(&[(RULES, ONE.into())]).unwrap();
        let p = t.file(RULES);
        let time = fs::metadata(&p).unwrap().modified().unwrap();
        let mut next = t.db();
        assert_eq!(next.open().unwrap().library.rules.len(), 1);
        assert!(!next.first_run);
        assert_eq!(fs::metadata(p).unwrap().modified().unwrap(), time);
        assert_eq!(t.bytes("shortcuts.json.bak"), b"[]");
    }
    #[test]
    fn corrupt_primary_is_preserved_and_restored() {
        let t = Temp::new();
        fs::write(t.file(RULES), b"{broken").unwrap();
        fs::write(t.file("shortcuts.json.bak"), ONE).unwrap();
        let mut d = t.db();
        assert_eq!(d.open().unwrap().library.rules.len(), 1);
        assert!(!d.notices.is_empty());
        assert_eq!(t.bytes(RULES), ONE.as_bytes());
        assert_eq!(t.bytes("shortcuts.json.bak"), ONE.as_bytes());
        assert!(fs::read_dir(&t.0).unwrap().flatten().any(|e| e
            .file_name()
            .to_string_lossy()
            .contains(".damaged-")
            && fs::read(e.path()).unwrap() == b"{broken"));
    }
    #[test]
    fn missing_primary_recovers() {
        let t = Temp::new();
        fs::write(t.file("shortcuts.json.bak"), ONE).unwrap();
        assert_eq!(t.db().open().unwrap().library.rules.len(), 1);
    }
    #[test]
    fn broken_pair_blocks_writes_until_repaired() {
        let t = Temp::new();
        let mut d = t.db();
        fs::write(t.file(RULES), "bad").unwrap();
        fs::write(t.file("shortcuts.json.bak"), "worse").unwrap();
        assert!(d.open().is_err());
        assert!(d.commit(&[(RULES, ONE.into())]).is_err());
        assert!(d.open().is_err());
        assert_eq!(
            fs::read_dir(&t.0)
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().contains(".damaged-"))
                .count(),
            2
        );
        assert_eq!(t.bytes(RULES), b"bad");
        assert_eq!(t.bytes("shortcuts.json.bak"), b"worse");
        fs::write(t.file("shortcuts.json.bak"), ONE).unwrap();
        d.open().unwrap();
        assert!(d.ready);
    }
    #[test]
    fn empty_existing_profile_is_not_a_fresh_install() {
        let t = Temp::new();
        t.db().open().unwrap();
        remove(&t.file(RULES)).unwrap();
        remove(&t.file("shortcuts.json.bak")).unwrap();
        assert!(t.db().open().is_err());
    }
    #[test]
    fn temp_creation_failure_preserves_existing_files() {
        let t = Temp::new();
        fs::write(t.file(RULES), ONE).unwrap();
        let blocked = t.file("occupied.tmp");
        fs::write(&blocked, "owned").unwrap();
        assert!(write_via(&t.file(RULES), b"[]", blocked).is_err());
        assert_eq!(t.bytes(RULES), ONE.as_bytes());
        assert_eq!(t.bytes("occupied.tmp"), b"owned");
    }
    #[cfg(windows)]
    #[test]
    fn read_only_destination_fails_then_retries() {
        let t = Temp::new();
        let mut d = t.db();
        d.open().unwrap();
        let p = t.file(RULES);
        let original = fs::metadata(&p).unwrap().permissions();
        let mut ro = original.clone();
        ro.set_readonly(true);
        fs::set_permissions(&p, ro).unwrap();
        let result = d.commit(&[(RULES, ONE.into())]);
        fs::set_permissions(&p, original).unwrap();
        assert!(result.is_err());
        assert_eq!(t.bytes(RULES), b"[]");
        d.commit(&[(RULES, ONE.into())]).unwrap();
    }
    #[test]
    fn import_failure_rolls_back_both_files() {
        let t = Temp::new();
        let mut d = t.db();
        d.open().unwrap();
        let snap = d.snapshot("import").unwrap();
        d.fail_after = Some(1);
        assert!(d
            .commit(&[(FOLDERS, F.into()), (RULES, ONE.into())])
            .is_err());
        assert_eq!(t.bytes(FOLDERS), b"[]");
        assert_eq!(t.bytes(RULES), b"[]");
        assert!(!t.file(JOURNAL).exists());
        assert_eq!(parse_set(&fs::read(snap).unwrap()).unwrap(), d.files);
        d.fail_after = None;
        d.commit(&[(FOLDERS, F.into()), (RULES, ONE.into())])
            .unwrap();
        let l = t.db().open().unwrap();
        assert_eq!((l.library.rules.len(), l.library.folders.len()), (1, 1));
    }
    #[test]
    fn interrupted_transaction_replays_on_open() {
        let t = Temp::new();
        let mut d = t.db();
        d.open().unwrap();
        fs::write(t.file(JOURNAL), encode(&d.files).unwrap()).unwrap();
        fs::write(t.file(FOLDERS), F).unwrap();
        assert!(t.db().open().unwrap().library.folders.is_empty());
        assert_eq!(t.bytes(FOLDERS), b"[]");
        assert!(!t.file(JOURNAL).exists());
    }
    #[test]
    fn external_change_is_not_overwritten() {
        let t = Temp::new();
        let mut d = t.db();
        d.open().unwrap();
        fs::write(t.file(RULES), ONE).unwrap();
        assert!(d.commit(&[(RULES, "[]".into())]).is_err());
        assert_eq!(t.bytes(RULES), ONE.as_bytes());
    }
    #[test]
    fn retention_and_daily_restore() {
        let t = Temp::new();
        fs::write(t.file(RULES), ONE).unwrap();
        let mut d = t.db();
        d.open().unwrap();
        let daily = d.snapshot("daily").unwrap();
        let original = fs::read(&daily).unwrap();
        d.commit(&[(RULES, "[]".into())]).unwrap();
        assert_eq!(fs::read(d.snapshot("daily").unwrap()).unwrap(), original);
        let dest = Temp::new();
        for (n, s) in parse_set(&original).unwrap() {
            fs::write(dest.file(&n), s).unwrap();
        }
        assert_eq!(dest.db().open().unwrap().library.rules.len(), 1);
        let dir = t.file("backups");
        for i in 1..=16 {
            fs::write(dir.join(format!("daily-200001{i:02}.json")), &original).unwrap()
        }
        fs::remove_file(daily).unwrap();
        d.snapshot("daily").unwrap();
        for _ in 0..7 {
            d.snapshot("import").unwrap();
        }
        for (prefix, count) in [("daily-", 14), ("import-", 5)] {
            assert_eq!(
                fs::read_dir(&dir)
                    .unwrap()
                    .flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
                    .count(),
                count
            );
        }
    }
    #[cfg(windows)]
    #[test]
    fn exclusive_read_lock_blocks_open_until_retry() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = Temp::new();
        let mut d = t.db();
        d.open().unwrap();
        d.commit(&[(RULES, ONE.into())]).unwrap();
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(t.file(RULES))
            .unwrap();
        assert!(d.open().is_err());
        assert!(!d.ready);
        drop(handle);
        assert_eq!(d.open().unwrap().library.rules.len(), 1);
        assert_eq!(t.bytes("shortcuts.json.bak"), b"[]");
    }
    #[test]
    fn import_snapshot_rejects_stale_data() {
        let t = Temp::new();
        let mut d = t.db();
        d.open().unwrap();
        fs::write(t.file(COUNTERS), r#"{"external":5}"#).unwrap();
        assert!(d.snapshot("import").is_err());
        assert_eq!(fs::read_dir(t.file("backups")).unwrap().count(), 1);
    }
    #[test]
    #[ignore = "requires SHUST_TEST_COPY pointing to an extracted legacy profile"]
    fn legacy_copy_roundtrip_if_supplied() {
        let dir = std::env::var_os("SHUST_TEST_COPY").expect("missing legacy fixture");
        // Never open the supplied directory for writing. Clone only the data documents.
        let t = Temp::new();
        for n in FILES {
            fs::copy(Path::new(&dir).join(n), t.file(n)).unwrap();
        }
        let mut d = t.db();
        let l = d.open().unwrap();
        super::super::persistence::validate_rules(&l.library.rules).unwrap();
        super::super::validate_folders(&l.library.folders).unwrap();
        super::super::validate_vars(&l.library.variables).unwrap();
        for n in FILES {
            assert_eq!(t.bytes(n), fs::read(Path::new(&dir).join(n)).unwrap());
        }
        let snap = parse_set(&fs::read(d.snapshot("daily").unwrap()).unwrap()).unwrap();
        assert_eq!(snap, d.files);
        println!(
            "Legacy copy verified: {} rules, {} folders",
            l.library.rules.len(),
            l.library.folders.len()
        );
    }
}
