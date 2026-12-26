//! All mutating entry points run under the same gate as scanning and selection.
use crate::{now, platform::verified, rules::Rules, store};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
};
use windows::{
    core::HSTRING,
    Win32::{Foundation::HANDLE, Storage::FileSystem::*},
};

const PREFIX: &str = ".smartcleaner-vault-";
pub fn reserved(p: &Path) -> bool {
    p.components().any(|n| {
        n.as_os_str()
            .to_string_lossy()
            .to_ascii_lowercase()
            .starts_with(PREFIX)
    })
}
pub fn init(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS vault (id INTEGER PRIMARY KEY AUTOINCREMENT,state TEXT NOT NULL,added INTEGER NOT NULL,record TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS vault_config(key TEXT PRIMARY KEY,value TEXT NOT NULL);
 INSERT OR IGNORE INTO vault_config VALUES('owner',lower(hex(randomblob(16)))),('days','0');")?;
    Ok(())
}
fn config(db: &Connection, key: &str) -> Result<String> {
    Ok(
        db.query_row("SELECT value FROM vault_config WHERE key=?", [key], |r| {
            r.get(0)
        })?,
    )
}
fn days(db: &Connection) -> Result<i64> {
    Ok(config(db, "days")?.parse()?)
}
fn drive(p: &Path) -> Result<&str> {
    let s = p.to_str().and_then(|s| s.get(..3)).context("badPath")?;
    ensure!(
        s.as_bytes()[0].is_ascii_alphabetic() && s.ends_with(":\\"),
        "badPath"
    );
    Ok(s)
}
fn base(db: &Connection, private: &Path, original: &Path) -> Result<PathBuf> {
    let vol = drive(original)?;
    let root = if drive(private)?.eq_ignore_ascii_case(vol) {
        private
    } else {
        Path::new(vol)
    };
    let owner = config(db, "owner")?;
    ensure!(
        owner.len() == 32 && owner.bytes().all(|x| x.is_ascii_hexdigit()),
        "badPath"
    );
    Ok(root.join(format!("{PREFIX}{owner}")))
}
fn mkdir(p: &Path) -> Result<()> {
    for a in p.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if absent(a) {
            fs::create_dir(a)?;
        }
        ensure!(verified(a)?.is_dir(), "badPath");
    }
    Ok(())
}
fn absent(p: &Path) -> bool {
    matches!(fs::symlink_metadata(p),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
fn rename(src: &Path, to: &Path) -> Result<()> {
    verified(src)?;
    verified(to.parent().context("badPath")?)?;
    ensure!(
        drive(src)?.eq_ignore_ascii_case(drive(to)?) && absent(to),
        "conflict"
    );
    // Neither REPLACE_EXISTING nor COPY_ALLOWED is set.
    unsafe {
        MoveFileExW(
            &HSTRING::from(src.as_os_str()),
            &HSTRING::from(to.as_os_str()),
            MOVEFILE_WRITE_THROUGH,
        )?;
    }
    Ok(())
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Mark {
    volume: u32,
    index: u64,
    created: u64,
    modified: u64,
    attrs: u32,
    dir: bool,
    size: u64,
    allocated: u64,
}
type Tree = BTreeMap<PathBuf, Mark>;
#[derive(Serialize, Deserialize)]
struct Record {
    original: PathBuf,
    tree: Tree,
    target: Option<PathBuf>,
}
impl Record {
    fn root(&self) -> &Mark {
        &self.tree[Path::new("")]
    }
    fn bytes(&self) -> u64 {
        self.tree.values().map(|e| e.size).sum()
    }
    fn allocated(&self) -> u64 {
        self.tree.values().map(|e| e.allocated).sum()
    }
}
fn inspect(p: &Path, delete: bool) -> Result<(File, Mark)> {
    verified(p)?;
    let f = File::options()
        .access_mode(if delete { 0x10080 } else { 0x80 })
        .share_mode(if delete { 0 } else { 7 })
        .custom_flags(0x02000000 | 0x00200000)
        .open(p)?;
    let m = f.metadata()?;
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    let mut standard = FILE_STANDARD_INFO::default();
    unsafe {
        let h = HANDLE(f.as_raw_handle());
        GetFileInformationByHandle(h, &mut i)?;
        GetFileInformationByHandleEx(
            h,
            FileStandardInfo,
            (&mut standard as *mut FILE_STANDARD_INFO).cast(),
            std::mem::size_of_val(&standard) as u32,
        )?;
    }
    ensure!(
        i.dwFileAttributes & (1 | 4 | 0x400 | 0x1000 | 0x40000 | 0x400000) == 0
            && (m.is_dir() || i.nNumberOfLinks == 1),
        "unsafeFile"
    );
    Ok((
        f,
        Mark {
            volume: i.dwVolumeSerialNumber,
            index: ((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64,
            created: m.creation_time(),
            modified: m.last_write_time(),
            attrs: i.dwFileAttributes,
            dir: m.is_dir(),
            size: if m.is_dir() { 0 } else { m.len() },
            allocated: standard.AllocationSize.max(0) as u64,
        },
    ))
}
fn collect(root: &Path) -> Result<Tree> {
    let mut work = vec![root.to_owned()];
    let mut tree = Tree::new();
    while let Some(path) = work.pop() {
        let (_, mark) = inspect(&path, false)?;
        if mark.dir {
            for child in fs::read_dir(&path)? {
                work.push(child?.path());
            }
        }
        ensure!(path.to_str().is_some(), "badPath");
        tree.insert(path.strip_prefix(root)?.to_owned(), mark);
    }
    Ok(tree)
}
fn matches_mark(a: &Mark, b: &Mark) -> bool {
    (a.volume, a.index, a.created, a.dir) == (b.volume, b.index, b.created, b.dir)
        && (a.dir || (a.size, a.modified) == (b.size, b.modified))
}
fn checked_tree(root: &Path, r: &Record, partial: bool) -> Result<Tree> {
    let tree = collect(root)?;
    ensure!(
        (partial || tree.len() == r.tree.len())
            && tree
                .iter()
                .all(|(path, m)| r.tree.get(path).is_some_and(|v| matches_mark(m, v))),
        "vaultChanged"
    );
    Ok(tree)
}
fn erase(p: &Path, expected: &Mark) -> Result<()> {
    let (file, m) = inspect(p, true)?;
    ensure!(matches_mark(&m, expected), "vaultChanged");
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    unsafe {
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of_val(&disposition) as u32,
        )?;
    }
    drop(file);
    ensure!(absent(p), "deleteFailed");
    Ok(())
}
fn save(db: &Connection, id: i64, state: &str, r: &Record) -> Result<()> {
    db.execute(
        "UPDATE vault SET state=?,record=? WHERE id=?",
        params![state, serde_json::to_string(r)?, id],
    )?;
    Ok(())
}
fn load(db: &Connection, id: i64) -> Result<(String, i64, Record)> {
    let (s, time, raw): (String, i64, String) = db.query_row(
        "SELECT state,added,record FROM vault WHERE id=?",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let r: Record = serde_json::from_str(&raw)?;
    ensure!(
        r.tree.contains_key(Path::new("")) && !reserved(&r.original),
        "badPath"
    );
    Ok((s, time, r))
}
fn stored(db: &Connection, dir: &Path, r: &Record, id: i64) -> Result<PathBuf> {
    Ok(base(db, dir, &r.original)?.join(format!("{id:016x}.data")))
}
fn history(db: &Connection, action: &str, p: &Path, size: u64, detail: &str) -> Result<()> {
    db.execute(
        "INSERT INTO history(time,action,path,size,n,detail) VALUES(?,?,?,?,1,?)",
        params![now(), action, p.to_str(), size, detail],
    )?;
    Ok(())
}
// Complete the catalog change and history entry in a single transaction.
fn finish(db: &Connection, id: i64, r: &Record, action: &str) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    if matches!(action, "vault" | "permanent") {
        let mut find = tx.prepare("SELECT id,parent,size FROM files WHERE path=?1 COLLATE NOCASE AND path=?1 AND created=?2")?;
        let row = find.query_row(params![r.original.to_str(), r.root().created], |q| {
            Ok((
                q.get::<_, i64>(0)?,
                q.get::<_, i64>(1)?,
                q.get::<_, i64>(2)?,
            ))
        });
        if let Ok((node, parent, size)) = row {
            tx.execute("WITH RECURSIVE children(i) AS (SELECT ?1 UNION ALL SELECT id FROM files JOIN children ON files.parent=i) DELETE FROM files WHERE id IN children",[node])?;
            tx.execute("WITH RECURSIVE ancestors(i) AS (SELECT ?1 UNION ALL SELECT parent FROM files JOIN ancestors ON files.id=i WHERE parent>0) UPDATE files SET size=max(0,size-?2) WHERE id IN ancestors",params![parent,size])?;
        }
    }
    if action == "vault" {
        save(&tx, id, "ready", r)?
    } else {
        tx.execute("DELETE FROM vault WHERE id=?", [id])?;
    }
    let path = if action == "restore" {
        r.target.as_ref().context("badPath")?
    } else {
        &r.original
    };
    history(&tx, action, path, r.bytes(), "")?;
    tx.commit()?;
    Ok(())
}
fn put(db: &Connection, dir: &Path, r: &Record, permanent: bool) -> Result<()> {
    ensure!(!reserved(&r.original), "badPath");
    let base = base(db, dir, &r.original)?;
    if !permanent {
        mkdir(&base)?;
    }
    // Commit the intent before touching the source, including the entire folder manifest.
    db.execute(
        "INSERT INTO vault(state,added,record) VALUES(?,?,?)",
        params![
            if permanent { "deleting" } else { "moving" },
            now(),
            serde_json::to_string(r)?
        ],
    )?;
    let id = db.last_insert_rowid();
    let target = stored(db, dir, r, id)?;
    let result = if permanent {
        ensure!(!r.root().dir, "unsafeFile");
        erase(&r.original, r.root())
    } else {
        ensure!(absent(&target), "conflict");
        checked_tree(&r.original, r, false)?;
        rename(&r.original, &target)
    };
    if let Err(e) = result {
        if !absent(&r.original) {
            db.execute("DELETE FROM vault WHERE id=?", [id])?;
        }
        return Err(e);
    }
    finish(db, id, r, if permanent { "permanent" } else { "vault" })
}
fn ids(db: &Connection, sql: &str) -> Result<Vec<i64>> {
    let mut q = db.prepare(sql)?;
    let values = q
        .query_map([], |q| q.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(values)
}
fn recover_one(db: &Connection, dir: &Path, id: i64) -> Result<()> {
    let (state, _, mut r) = load(db, id)?;
    let p = stored(db, dir, &r, id)?;
    let vol = drive(&r.original)?;
    verified(Path::new(vol))?;
    let mut serial = 0u32;
    unsafe {
        GetVolumeInformationW(
            &HSTRING::from(vol),
            None,
            Some(&mut serial),
            None,
            None,
            None,
        )?;
    }
    ensure!(serial == r.root().volume, "unavailable");
    match state.as_str() {
        "moving" if !absent(&p) => {
            checked_tree(&p, &r, false)?;
            finish(db, id, &r, "vault")?;
        }
        "moving" if !absent(&r.original) => {
            db.execute("DELETE FROM vault WHERE id=?", [id])?;
        }
        "deleting" => {
            verified(r.original.parent().context("badPath")?)?;
            if absent(&r.original) {
                finish(db, id, &r, "permanent")?;
            } else {
                db.execute("DELETE FROM vault WHERE id=?", [id])?;
            }
        }
        "restoring" if absent(&p) => {
            let dst = r.target.as_ref().context("badPath")?;
            checked_tree(dst, &r, false)?;
            finish(db, id, &r, "restore")?;
        }
        "restoring" => {
            r.target = None;
            save(db, id, "ready", &r)?;
        }
        "purging" if absent(&p) => {
            verified(p.parent().context("badPath")?)?;
            finish(db, id, &r, "purge")?;
        }
        "purging" => {
            r.tree = checked_tree(&p, &r, true)?;
            save(db, id, "ready", &r)?;
        }
        _ => (),
    }
    Ok(())
}
pub fn recover(db: &Connection, dir: &Path) -> Result<()> {
    for id in ids(db, "SELECT id FROM vault WHERE state!='ready'")? {
        let _ = recover_one(db, dir, id);
    }
    Ok(())
}
fn destination(original: &Path) -> Result<PathBuf> {
    let parent = original.parent().context("badPath")?;
    mkdir(parent)?;
    if absent(original) {
        return Ok(original.to_owned());
    }
    let name = original.file_stem().context("badPath")?.to_string_lossy();
    let ext = original
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for n in 1..=10000 {
        let p = parent.join(format!("{name} ({n}){ext}"));
        if absent(&p) {
            return Ok(p);
        }
    }
    anyhow::bail!("conflict")
}
fn apply(
    db: &Connection,
    dir: &Path,
    id: i64,
    restore: bool,
) -> Result<(u64, u64, Option<PathBuf>)> {
    let (state, _, mut r) = load(db, id)?;
    ensure!(state == "ready", "unavailable");
    let p = stored(db, dir, &r, id)?;
    let tree = checked_tree(&p, &r, false)?;
    if restore {
        let dst = destination(&r.original)?;
        r.target = Some(dst.clone());
        save(db, id, "restoring", &r)?;
        rename(&p, &dst)?;
        finish(db, id, &r, "restore")?;
        Ok((r.bytes(), 0, Some(dst)))
    } else {
        save(db, id, "purging", &r)?;
        // Only remove the entries validated against the manifest, children first.
        for (rel, m) in tree.iter().rev() {
            let path = if rel.as_os_str().is_empty() {
                p.clone()
            } else {
                p.join(rel)
            };
            erase(&path, m)?;
        }
        finish(db, id, &r, "purge")?;
        Ok((r.bytes(), r.allocated(), None))
    }
}

#[derive(Default)]
struct Meter(BTreeMap<String, Option<u64>>);
impl Meter {
    fn read(volume: &str) -> Option<u64> {
        let mut bytes = 0;
        unsafe {
            GetDiskFreeSpaceExW(&HSTRING::from(volume), None, None, Some(&mut bytes)).ok()?;
        }
        Some(bytes)
    }
    fn watch(&mut self, path: &Path) {
        if let Ok(v) = drive(path) {
            self.0
                .entry(v.to_ascii_uppercase())
                .or_insert_with(|| Self::read(v));
        }
    }
    fn change(&self) -> Option<i64> {
        if self.0.is_empty() {
            return None;
        }
        let mut n = 0;
        for (path, before) in &self.0 {
            n += Self::read(path)? as i64 - (*before)? as i64;
        }
        Some(n)
    }
}
#[derive(Serialize, Default)]
struct Summary {
    count: u64,
    size: u64,
    freed: u64,
    delta: Option<i64>,
    failed: u64,
    errors: Vec<String>,
    restored: Vec<PathBuf>,
}
impl Summary {
    fn add(&mut self, result: Result<(u64, u64, Option<PathBuf>)>) {
        match result {
            Ok((size, allocated, path)) => {
                self.count += 1;
                self.size += size;
                self.freed += allocated;
                if let Some(p) = path {
                    self.restored.push(p);
                }
            }
            Err(e) => {
                self.failed += 1;
                if self.errors.len() < 5 {
                    self.errors.push(e.to_string());
                }
            }
        }
    }
}
fn batch(db: &Connection, dir: &Path, ids: Vec<i64>, restore: bool) -> Result<Value> {
    let mut result = Summary::default();
    let mut meter = Meter::default();
    let mut seen = HashSet::new();
    for id in ids {
        if seen.insert(id) {
            if !restore {
                if let Ok((_, _, record)) = load(db, id) {
                    meter.watch(&record.original);
                }
            }
            let op = apply(db, dir, id, restore);
            if op.is_err() {
                let _ = recover_one(db, dir, id);
            }
            result.add(op)
        }
    }
    result.delta = meter.change();
    Ok(json!(result))
}
pub fn expire(db: &Connection, dir: &Path) -> Result<Value> {
    let days = days(db)?;
    if matches!(days, 7 | 14 | 30) {
        let expired = ids(
            db,
            &format!(
                "SELECT id FROM vault WHERE state='ready' AND added<={}",
                now() - days * 86400
            ),
        )?;
        return batch(db, dir, expired, false);
    }
    Ok(Value::Null)
}
pub fn handle(db: &Connection, dir: &Path, op: &str, a: &Value, rules: &Rules) -> Result<Value> {
    db.execute_batch("PRAGMA synchronous=FULL;")?;
    recover(db, dir)?;
    match op {
        "retention" => {
            let n = a["days"].as_i64().context("badDays")?;
            ensure!(
                matches!(n, 0 | 7 | 14 | 30) && (n == 0 || a["confirmed"] == true),
                "badDays"
            );
            db.execute(
                "UPDATE vault_config SET value=? WHERE key='days'",
                [n.to_string()],
            )?;
            expire(db, dir)
        }
        "vault" => {
            let mut entries = vec![];
            for id in ids(db, "SELECT id FROM vault ORDER BY added DESC,id DESC")? {
                let (state, time, r) = load(db, id)?;
                let p = stored(db, dir, &r, id)?;
                let ready = state == "ready"
                    && inspect(&p, false).is_ok_and(|(_, m)| matches_mark(&m, r.root()));
                let orig = &r.original;
                entries.push(json!({"id":id,"path":orig,"name":orig.file_name().unwrap_or_default().to_string_lossy(),"drive":drive(orig)?,"size":r.bytes(),"allocated":r.allocated(),"time":time,"dir":r.root().dir,"ready":ready,"modified":crate::rules::seconds(r.root().modified)}));
            }
            Ok(json!({"items":entries,"days":days(db)?}))
        }
        "restore" | "purge" => {
            let restore = op == "restore";
            ensure!(
                restore || a["permanentConfirmed"] == true,
                "confirmPermanent"
            );
            let items: Vec<i64> = serde_json::from_value(a["ids"].clone())?;
            ensure!(!items.is_empty(), "empty");
            batch(db, dir, items, restore)
        }
        "folderVault" => {
            let id = a["id"].as_i64().context("unsafeFile")?;
            let path:String=db.query_row("SELECT path FROM files WHERE id=? AND kind='tempFolder' AND risk='yellow' AND dir=1",[id],|r|r.get(0))?;
            ensure!(a["confirmed"] == true && a["path"] == path, "unsafeFile");
            let original = PathBuf::from(&path);
            let tree = collect(&original)?;
            let count:usize=db.query_row("WITH RECURSIVE children(i) AS (SELECT ?1 UNION ALL SELECT id FROM files JOIN children ON files.parent=i) SELECT count(*) FROM children",[id],|r|r.get(0))?;
            ensure!(tree.len() == count, "folderUnsafe");
            for (rel, m) in &tree {
                let p = if rel.as_os_str().is_empty() {
                    original.clone()
                } else {
                    original.join(rel)
                };
                // Directory timestamps can lag after a rename. Match creation time and verify every child independently.
                let entry: i64 = db.query_row(
                    "SELECT id FROM files WHERE path=?1 COLLATE NOCASE AND path=?1 AND (dir=1 OR stamp=?2) AND created=?3 AND dir=?4",
                    params![p.to_str(), m.modified, m.created, m.dir],
                    |q| q.get(0),
                ).context("folderUnsafe")?;
                if m.dir {
                    let f = rules.analyze(&p, &verified(&p)?);
                    ensure!(f.kind == "tempFolder" && f.risk == "yellow", "folderUnsafe");
                } else {
                    ensure!(store::validate(db, entry, rules).is_ok(), "folderUnsafe");
                }
            }
            let r = Record {
                original,
                tree,
                target: None,
            };
            put(db, dir, &r, false)?;
            Ok(json!({"count":1,"size":r.bytes(),"freed":0,"failed":0,"errors":[]}))
        }
        _ => anyhow::bail!("badAction"),
    }
}
pub fn clean(db: &Connection, dir: &Path, rules: &Rules, permanent: bool) -> Result<Value> {
    db.execute_batch("PRAGMA synchronous=FULL;")?;
    let selected = ids(db, "SELECT id FROM files WHERE selected=1")?;
    ensure!(!selected.is_empty(), "empty");
    let mut result = Summary::default();
    let mut meter = Meter::default();
    for id in selected {
        let op = (|| -> Result<_> {
            let (original, size, created, stamp) = store::validate(db, id, rules)?;
            let tree = collect(&original)?;
            let r = Record {
                original,
                tree,
                target: None,
            };
            ensure!(
                r.root().created == created
                    && r.root().modified == stamp
                    && r.bytes() == size
                    && !r.root().dir,
                "vaultChanged"
            );
            if permanent {
                meter.watch(&r.original);
            }
            put(db, dir, &r, permanent)?;
            Ok((size, if permanent { r.allocated() } else { 0 }, None))
        })();
        if let Err(e) = &op {
            let path: String =
                db.query_row("SELECT path FROM files WHERE id=?", [id], |row| row.get(0))?;
            db.execute("UPDATE files SET selected=0 WHERE id=?", [id])?;
            history(db, "skip", Path::new(&path), 0, &e.to_string())?;
        }
        result.add(op)
    }
    db.execute("UPDATE files SET hash=NULL,keeper=0 WHERE keeper AND hash IS NOT NULL AND NOT EXISTS (SELECT 1 FROM files b WHERE b.hash=files.hash AND b.keeper=0)",[])?;
    result.delta = meter.change();
    Ok(json!(result))
}
