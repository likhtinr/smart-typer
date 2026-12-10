use super::*;
use std::io::Read;
use std::path::Path;
use tauri_plugin_dialog::DialogExt;

const LIMIT: u64 = 64 * 1024 * 1024;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Database {
    rules: Vec<ShortcutRule>,
    folders: Vec<Folder>,
    variables: Vec<UserVar>,
    counters: HashMap<String, u64>,
    stats: UsageStats,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Backup {
    format: String,
    version: u32,
    created_at: String,
    database: Database,
}
impl Database {
    fn current(s: &AppStateData) -> Self {
        Self {
            rules: s.rules.clone(),
            folders: s.folders.clone(),
            variables: s.raw_vars.clone(),
            counters: s.counters.clone(),
            stats: s.stats.clone(),
        }
    }
    fn validate(&mut self) -> Res<()> {
        validate_changes(&self.rules, &[])?;
        validate_folders(&self.folders)?;
        for v in &mut self.variables {
            if v.id.is_empty() {
                v.id = random_uuid_v4()
            }
        }
        validate_vars(&self.variables)?;
        let ids: HashSet<_> = self.folders.iter().map(|f| f.id.as_str()).collect();
        if ids.contains("")
            || self.rules.iter().any(|r| {
                r.folder_id
                    .as_deref()
                    .is_some_and(|id| !id.is_empty() && !ids.contains(id))
            })
        {
            return Err("Проверьте привязки правил к папкам.".into());
        }
        Ok(())
    }
    fn write(&self, d: &mut Disk, restore: bool) -> Res<()> {
        let mut files = vec![
            (RULES, encode(&self.rules)?),
            (FOLDERS, encode(&self.folders)?),
        ];
        if restore {
            files.extend([
                (VARS, encode(&self.variables)?),
                (COUNTERS, encode(&self.counters)?),
                (STATS, encode(&self.stats)?),
            ])
        }
        d.snapshot("import")?;
        d.commit(&files)
    }
    fn export(self, full: bool) -> Res<String> {
        let text = if full {
            encode(&Backup {
                format: "shustropis-database".into(),
                version: 1,
                created_at: Local::now().to_rfc3339(),
                database: self,
            })?
        } else {
            encode(&ExportData {
                app: "Shustropis".into(),
                version: 1,
                exported_at: Local::now().to_rfc3339(),
                folders: self.folders,
                rules: self.rules.into_iter().filter(|r| !r.is_deleted).collect(),
            })?
        };
        if text.len() as u64 > LIMIT {
            return Err("Файл превышает 64 МБ.".into());
        }
        Ok(text)
    }
}
fn parse<T: serde::de::DeserializeOwned>(s: &str) -> Res<T> {
    serde_json::from_str(s).map_err(|e| {
        format!(
            "Ошибка формата JSON, строка {}, позиция {}.",
            e.line(),
            e.column()
        )
    })
}
fn decode_backup(raw: &str) -> Res<Database> {
    let value: serde_json::Value = parse(raw)?;
    let mut db = if value.get("format").is_some() {
        let b: Backup = parse(raw)?;
        if b.format != "shustropis-database" || b.version != 1 {
            return Err("Неизвестная версия резервной копии.".into());
        }
        b.database
    } else {
        // Daily and pre-import snapshots contain the five original JSON documents as strings.
        let m: HashMap<String, String> = parse(raw)?;
        let get = |key: &str| {
            m.get(key)
                .map(String::as_str)
                .ok_or_else(|| format!("В снимке нет {key}"))
        };
        if m.len() != 5 {
            return Err("Выберите полную копию базы или локальный снимок.".into());
        }
        Database {
            rules: parse(get(RULES)?)?,
            folders: parse(get(FOLDERS)?)?,
            variables: parse(get(VARS)?)?,
            counters: parse(get(COUNTERS)?)?,
            stats: parse(get(STATS)?)?,
        }
    };
    db.validate()?;
    Ok(db)
}
fn decode_shared(raw: &str) -> Res<(Vec<Folder>, Vec<ShortcutRule>)> {
    let (folders, mut rules) = if raw.trim_start().starts_with('[') {
        (vec![], parse::<Vec<ShortcutRule>>(raw)?)
    } else {
        let data: ExportData = parse(raw)?;
        if data.version != 1 {
            return Err("Неизвестная версия файла шаблонов.".into());
        }
        (data.folders, data.rules)
    };
    rules.retain(|r| !r.is_deleted);
    validate_changes(&rules, &[])?;
    validate_folders(&folders)?;
    Ok((folders, rules))
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    id: String,
    restore: bool,
    filename: String,
    rules: Vec<ShortcutRule>,
    folders: usize,
    variables: usize,
    variable_preview: Vec<UserVar>,
    local_names: Vec<String>,
    counters: usize,
    stats: usize,
    skipped: usize,
    access: privacy::Access,
    risky: Vec<String>,
}
struct Pending {
    id: String,
    restore: bool,
    base: serde_json::Value,
    db: Database,
    sensitive: bool,
}
#[derive(Default)]
pub struct Inbox(Mutex<Option<Pending>>);

fn fingerprint(db: &Database, restore: bool) -> Res<serde_json::Value> {
    // Map ordering must not affect comparisons. A merge never replaces live stats or counters.
    if restore {
        serde_json::to_value(db).map_err(|e| e.to_string())
    } else {
        serde_json::to_value((&db.rules, &db.folders, &db.variables)).map_err(|e| e.to_string())
    }
}
fn stage(raw: &str, restore: bool, filename: String, mut db: Database) -> Res<(Review, Pending)> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let base = fingerprint(&db, restore)?;
    let (start, folders, skipped) = if restore {
        db = decode_backup(raw)?;
        (0, db.folders.len(), 0)
    } else {
        let (f, r) = decode_shared(raw)?;
        let start = db.rules.len();
        let report = merge_import(&mut db.folders, &mut db.rules, f, r);
        validate_changes(&db.rules, &db.rules[..start])?;
        validate_folders(&db.folders)?;
        (start, report.folders_added, report.rules_skipped)
    };
    let vars = vars_map(&db.variables);
    let mut access = privacy::Access::default();
    let mut risky = vec![];
    let mut names = std::collections::BTreeSet::new();
    for r in &db.rules[start..] {
        let mut a = privacy::Access::default();
        let mut local = false;
        for text in &r.contents {
            if !restore {
                let mut rest = text.as_str();
                while let Some((_, tail)) = rest.split_once("{{") {
                    let Some((token, next)) = tail.split_once("}}") else {
                        break;
                    };
                    if vars.contains_key(token.trim()) {
                        names.insert(token.trim().to_owned());
                        local = true
                    }
                    rest = next;
                }
            }
            a.merge(privacy::access(text, &vars))
        }
        if a.any() || local {
            risky.push(r.id.clone())
        }
        access.merge(a);
    }
    if restore {
        for v in &db.variables {
            access.merge(privacy::access(&v.value, &vars))
        }
    }
    let id = random_uuid_v4();
    let sensitive = access.any() || !names.is_empty();
    let review = Review {
        variable_preview: if restore {
            db.variables.clone()
        } else {
            vec![]
        },
        local_names: names.into_iter().collect(),
        id: id.clone(),
        restore,
        filename,
        rules: db.rules[start..].to_vec(),
        folders,
        skipped,
        variables: if restore { db.variables.len() } else { 0 },
        counters: if restore { db.counters.len() } else { 0 },
        stats: if restore { db.stats.per_rule.len() } else { 0 },
        access,
        risky,
    };
    Ok((
        review,
        Pending {
            id,
            restore,
            base,
            db,
            sensitive,
        },
    ))
}
impl Pending {
    fn check(&self, id: &str, approved: bool, current: &Database) -> Res<()> {
        if self.id != id {
            return Err("Откройте файл заново.".into());
        }
        if self.sensitive && !approved {
            return Err("Подтвердите доступ шаблонов перед импортом.".into());
        }
        if fingerprint(current, self.restore)? != self.base {
            return Err("База изменилась во время просмотра. Откройте файл заново.".into());
        }
        Ok(())
    }
}
fn read_file(path: &Path) -> Res<String> {
    let mut bytes = vec![];
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Файл превышает 64 МБ.".into());
    }
    String::from_utf8(bytes).map_err(|_| "Нужен JSON в кодировке UTF-8.".into())
}
fn write_file(root: &Path, path: &Path, text: &str) -> Res<()> {
    let parent = path
        .parent()
        .ok_or("Нет папки")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let inside = |p: &Path| {
        Path::new(&parent.to_string_lossy().to_lowercase())
            .starts_with(p.to_string_lossy().to_lowercase())
    };
    if inside(&root)
        || root.parent().is_some_and(|p| {
            inside(&p.join("com.smarttyper.desktop"))
                || inside(&p.join("com.smarttyper.desktop.dev"))
        })
    {
        return Err("Выберите папку вне базы приложения.".into());
    }
    storage::atomic(path, text.as_bytes())?;
    if read_file(path)? != text {
        return Err("Не удалось проверить сохранённый файл.".into());
    }
    Ok(())
}
#[tauri::command]
pub async fn export_data(app: AppHandle, full: bool) -> Res<String> {
    let name = if full {
        "shustropis-backup"
    } else {
        "shustropis-templates"
    };
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("JSON", &["json"])
        .set_file_name(format!(
            "{}-{}.json",
            name,
            Local::now().format("%Y%m%d-%H%M%S")
        ))
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(String::new());
    };
    export_path(&app, &path, full)?;
    Ok(path.to_string_lossy().into())
}
fn export_path(app: &AppHandle, path: &Path, full: bool) -> Res<()> {
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    d.writable()?;
    let state = app.state::<AppState>();
    flush_stats(&mut d, &state)?;
    let db = Database::current(&*lock(&state)?);
    let root = d.dir.clone();
    drop(d);
    write_file(&root, path, &db.export(full)?)
}
#[tauri::command]
pub async fn review_import(app: AppHandle, restore: bool) -> Res<Option<Review>> {
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("JSON", &["json"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(None);
    };
    review_path(&app, &path, restore).map(Some)
}
fn review_path(app: &AppHandle, path: &Path, restore: bool) -> Res<Review> {
    let inbox = app.state::<Inbox>();
    let mut pending = lock(&inbox.0)?;
    *pending = None;
    let raw = read_file(path)?;
    let state = app.state::<AppState>();
    let db = Database::current(&*lock(&state)?);
    let (review, entry) = stage(
        &raw,
        restore,
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        db,
    )?;
    *pending = Some(entry);
    Ok(review)
}
#[tauri::command]
pub fn cancel_import(app: AppHandle, id: String) -> Res<()> {
    let inbox = app.state::<Inbox>();
    let mut p = lock(&inbox.0)?;
    if p.as_ref().is_some_and(|v| v.id == id) {
        *p = None
    }
    Ok(())
}
#[tauri::command]
pub fn apply_import(app: AppHandle, id: String, approved: bool, replace: bool) -> Res<View> {
    let inbox = app.state::<Inbox>();
    let mut slot = lock(&inbox.0)?;
    let entry = slot.as_ref().ok_or("Сначала выберите файл.")?;
    if entry.restore != replace {
        return Err("Подтвердите режим импорта.".into());
    }
    let gate = app.state::<Gate>();
    let mut d = lock(&gate)?;
    d.writable()?;
    if d.active != 0 {
        return Err("Дождитесь завершения вставки.".into());
    }
    let state = app.state::<AppState>();
    flush_stats(&mut d, &state)?;
    let current = {
        let s = lock(&state)?;
        if !s.pending_asks.is_empty() || s.pending_foreground.is_some() {
            return Err("Закройте панель фраз и форму ввода.".into());
        }
        Database::current(&s)
    };
    entry.check(&id, approved, &current)?;
    entry.db.write(&mut d, entry.restore)?;
    let Pending { restore, db, .. } = slot.take().unwrap();
    let mut s = lock(&state)?;
    s.rules = db.rules;
    s.folders = db.folders;
    if restore {
        s.vars = vars_map(&db.variables);
        s.raw_vars = db.variables;
        s.counters = db.counters;
        s.stats = db.stats;
        s.preview_ticket = None;
        d.stats_dirty = false;
        d.first_run = false;
    }
    s.buffer.clear();
    s.last_input = None;
    s.generation = s.generation.wrapping_add(1);
    #[cfg(windows)]
    delivery::cancel_render();
    Ok(view(&d, &s))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Database {
        let rules:Vec<ShortcutRule>=parse(r#"[{"id":"a","trigger":"hello","description":"A","contents":["{{sig}}"],"activation":"!","folderId":"f"},{"id":"b","trigger":"old","description":"","contents":["gone"],"activation":"!","isDeleted":true}]"#).unwrap();
        Database {
            rules,
            folders: vec![Folder {
                id: "f".into(),
                name: "Folder".into(),
            }],
            variables: vec![UserVar {
                id: "v".into(),
                name: "sig".into(),
                value: "{{clipboard}} {{env:TEST}}".into(),
                enabled: true,
            }],
            counters: HashMap::from([("n".into(), 9007199254740993)]),
            stats: UsageStats {
                per_rule: HashMap::from([(
                    "a".into(),
                    RuleStat {
                        count: 24,
                        ..Default::default()
                    },
                )]),
            },
        }
    }
    #[test]
    fn screenshots_survive_both_exports_and_invalid_import_is_rejected() {
        let mut db = sample();
        let image = crate::images::test_png();
        db.rules[0].screenshots = parse(&encode(&vec![&image]).unwrap()).unwrap();
        let full = db.clone().export(true).unwrap();
        let share = db.clone().export(false).unwrap();
        for rules in [decode_backup(&full).unwrap().rules, decode_shared(&share).unwrap().1] {
            assert_eq!(encode(&rules[0].screenshots).unwrap(), encode(&vec![&image]).unwrap());
        }
        assert!(decode_backup(&full.replace(&image, "broken")).is_err());
        assert!(decode_shared(&share.replace(&image, "broken")).is_err());
    }
    #[test]
    fn full_and_share_have_different_contents() {
        let db = sample();
        let full = db.clone().export(true).unwrap();
        let share = db.clone().export(false).unwrap();
        assert_eq!(
            encode(&decode_backup(&full).unwrap()).unwrap(),
            encode(&db).unwrap()
        );
        let (f, r) = decode_shared(&share).unwrap();
        assert_eq!((f.len(), r.len()), (1, 1));
        for secret in ["env:TEST", "gone", "9007199254740993", "per_rule"] {
            assert!(!share.contains(secret))
        }
        assert!(decode_shared(&full).is_err());
        assert!(decode_backup(&share).is_err());
        assert!(decode_backup(&full.replace("\"version\": 1", "\"version\": 99")).is_err());
        assert!(decode_shared("[{}]").is_err());
    }
    #[test]
    fn review_is_bound_to_content_permissions_and_current_library() {
        let mut db = sample();
        db.rules.clear();
        let raw = sample().export(false).unwrap();
        let (review, p) = stage(&raw, false, "x".into(), db.clone()).unwrap();
        assert!(review.access.clipboard && review.access.environment);
        assert_eq!(review.risky, ["a"]);
        assert!(db.rules.is_empty());
        assert!(p.check(&review.id, false, &db).is_err());
        assert!(p.check("wrong", true, &db).is_err());
        assert!(p.check(&review.id, true, &db).is_ok());
        db.variables[0].value = "changed".into();
        assert!(p.check(&review.id, true, &db).is_err());
    }
    #[test]
    fn plain_private_variable_needs_consent_without_exposing_its_value() {
        let mut db = sample();
        db.rules.clear();
        db.variables[0].value = "PRIVATE_TEST_VALUE".into();
        let (r, p) = stage(
            &sample().export(false).unwrap(),
            false,
            "file".into(),
            db.clone(),
        )
        .unwrap();
        assert_eq!(r.local_names, ["sig"]);
        assert!(!encode(&r).unwrap().contains("PRIVATE_TEST_VALUE"));
        assert!(p.check(&r.id, false, &db).is_err());
    }
    #[test]
    fn legacy_and_duplicate_imports_are_safe() {
        let db = sample();
        let raw = encode(&db.rules).unwrap();
        let (r, p) = stage(&raw, false, "file".into(), db.clone()).unwrap();
        assert_eq!(r.skipped, 1);
        assert!(r.rules.is_empty());
        assert_eq!(p.db.rules.len(), 2);
        let (review, entry) = stage(
            &db.clone().export(true).unwrap(),
            true,
            "copy".into(),
            db.clone(),
        )
        .unwrap();
        assert!(entry.check(&review.id, false, &db).is_err());
        let mut newer = db;
        newer.counters.insert("n".into(), 1);
        assert!(entry.check(&review.id, true, &newer).is_err());
    }
    #[test]
    fn restore_roundtrip_snapshot_and_interrupted_transaction() {
        let root = std::env::temp_dir().join(random_uuid_v4());
        fs::create_dir(&root).unwrap();
        let mut disk = Disk::new(root.clone());
        disk.open().unwrap();
        let old = disk.snapshot("daily").unwrap();
        let empty = decode_backup(&read_file(&old).unwrap()).unwrap();
        let mut db = sample();
        let image = crate::images::test_png();
        db.rules[0].screenshots = parse(&encode(&vec![&image]).unwrap()).unwrap();
        disk.fail_after = Some(2);
        assert!(db.write(&mut disk, true).is_err());
        let mut disk = Disk::new(root.clone());
        let after = disk.open().unwrap();
        assert!(
            after.library.rules.is_empty()
                && after.counters.is_empty()
                && after.stats.per_rule.is_empty()
        );
        db.write(&mut disk, true).unwrap();
        let snap = disk.snapshot("import").unwrap();
        let restored = decode_backup(&read_file(&snap).unwrap()).unwrap();
        assert_eq!(encode(&restored).unwrap(), encode(&db).unwrap());
        assert!(write_file(&root, &root.join(RULES), "[]").is_err());
        empty.write(&mut disk, true).unwrap();
        restored.write(&mut disk, true).unwrap();
        let data = Disk::new(root.clone()).open().unwrap();
        assert_eq!(data.counters["n"], 9007199254740993);
        assert_eq!(data.stats.per_rule["a"].count, 24);
        assert!(data.library.rules[1].is_deleted);
        assert_eq!(encode(&data.library.rules[0].screenshots).unwrap(), encode(&vec![image]).unwrap());
        assert_eq!(data.library.variables.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
