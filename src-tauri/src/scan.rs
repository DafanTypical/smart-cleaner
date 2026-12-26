use crate::{
    now,
    platform::verified,
    rules::{seconds, Rules},
};
use anyhow::{ensure, Result};
use rayon::prelude::*;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::SyncSender,
    },
};

#[derive(Default)]
pub struct Progress {
    pub cancel: AtomicBool,
    pub count: AtomicU64,
    pub bytes: AtomicU64,
    pub skipped: AtomicU64,
    pub phase: AtomicU64,
    pub done: AtomicU64,
    pub total: AtomicU64,
}
impl Progress {
    pub fn view(&self) -> Value {
        let read = |a: &AtomicU64| a.load(Relaxed);
        json!({"count":read(&self.count),"bytes":read(&self.bytes),"skipped":read(&self.skipped),"phase":read(&self.phase),"done":read(&self.done),"total":read(&self.total),"cancel":self.cancel.load(Relaxed)})
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Relaxed), "stopped");
        Ok(())
    }
    fn skip(&self) {
        self.skipped.fetch_add(1, Relaxed);
    }
}
const INDEX:&str="CREATE INDEX IF NOT EXISTS parent ON files(parent,size); CREATE INDEX IF NOT EXISTS by_path ON files(path COLLATE NOCASE); CREATE INDEX IF NOT EXISTS by_size ON files(size); CREATE INDEX IF NOT EXISTS by_kind ON files(kind,risk); CREATE INDEX IF NOT EXISTS by_hash ON files(hash) WHERE hash IS NOT NULL;";
pub fn init(db: &Connection) -> Result<()> {
    db.execute_batch("PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS files(id INTEGER PRIMARY KEY,parent INTEGER,path TEXT,size INTEGER,stamp INTEGER,access INTEGER,dir INTEGER,ext TEXT,kind TEXT,risk TEXT,app TEXT,canhash INTEGER,hash TEXT,keeper INTEGER DEFAULT 0,selected INTEGER DEFAULT 0);
 CREATE TABLE IF NOT EXISTS meta(root TEXT,time INTEGER,skipped INTEGER,hashes INTEGER);
 CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY,time INTEGER,action TEXT,path TEXT,size INTEGER,n INTEGER,detail TEXT);
 UPDATE files SET selected=0 WHERE selected=1;")?;
    if db.prepare("SELECT created FROM files LIMIT 0").is_err() {
        db.execute_batch("ALTER TABLE files ADD COLUMN created INTEGER DEFAULT 0")?;
    }
    db.execute_batch("CREATE INDEX IF NOT EXISTS selected_files ON files(size) WHERE selected=1;")?;
    db.execute_batch(INDEX)?;
    crate::vault::init(db)?;
    Ok(())
}
struct Entry {
    parent: u64,
    id: u64,
    path: PathBuf,
    m: fs::Metadata,
}
struct Walker<'a> {
    seq: AtomicU64,
    p: &'a Progress,
    private: &'a Path,
    tx: SyncSender<Entry>,
}
impl Walker<'_> {
    fn walk<'a>(&'a self, scope: &rayon::ScopeFifo<'a>, path: PathBuf, parent: u64) {
        if self.p.cancel.load(Relaxed) {
            return;
        }
        if verified(&path).is_err() {
            self.p.skip();
            return;
        }
        let Ok(items) = fs::read_dir(&path) else {
            self.p.skip();
            return;
        };
        for item in items {
            if self.p.cancel.load(Relaxed) {
                break;
            }
            let Ok(item) = item else {
                self.p.skip();
                continue;
            };
            let path = item.path();
            let Ok(m) = item.metadata() else {
                self.p.skip();
                continue;
            };
            if path.to_str().is_none()
                || path == self.private
                || crate::vault::reserved(Path::new(&item.file_name()))
                || m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
                || item.file_name().eq_ignore_ascii_case("$Recycle.Bin")
                || item
                    .file_name()
                    .eq_ignore_ascii_case("System Volume Information")
            {
                self.p.skip();
                continue;
            }
            let id = self.seq.fetch_add(1, Relaxed);
            let dir = m.is_dir();
            if self
                .tx
                .send(Entry {
                    parent,
                    id,
                    path: path.clone(),
                    m,
                })
                .is_err()
            {
                return;
            }
            if dir {
                scope.spawn_fifo(move |s| self.walk(s, path, id))
            }
        }
    }
}
pub fn digest(path: &Path, size: u64, stamp: u64, p: &Progress) -> Result<String> {
    verified(path)?;
    let mut f = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(path)?;
    let m = f.metadata()?;
    ensure!(
        m.len() == size && m.last_write_time() == stamp && m.file_attributes() & 0x400 == 0,
        "changed"
    );
    let mut hash = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        p.check()?;
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().to_hex().to_string())
}
fn duplicates(db: &Connection, p: &Progress) -> Result<()> {
    p.phase.store(2, Relaxed);
    db.execute_batch("CREATE TEMP TABLE candidates AS SELECT id FROM files WHERE canhash=1 AND size IN (SELECT size FROM files WHERE canhash=1 GROUP BY size HAVING count(*)>1);
 CREATE TEMP TABLE hashes(h TEXT PRIMARY KEY,id INTEGER);")?;
    p.total.store(
        db.query_row("SELECT count(*) FROM candidates", [], |r| r.get(0))?,
        Relaxed,
    );
    let mut stmt = db.prepare("SELECT id,path,size,stamp FROM candidates JOIN files USING(id)")?;
    let mut rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, u64>(2)?,
            r.get::<_, u64>(3)?,
        ))
    })?;
    let mut add = db.prepare("INSERT OR IGNORE INTO hashes VALUES(?,?)")?;
    let mut mark=db.prepare("UPDATE files SET hash=?1,keeper=(id!=?2) WHERE id=?2 OR id=(SELECT id FROM hashes WHERE h=?1)")?;
    loop {
        p.check()?;
        let group = rows.by_ref().take(128).collect::<Result<Vec<_>, _>>()?;
        if group.is_empty() {
            break;
        }
        let results: Vec<_> = group
            .par_iter()
            .map(|(id, path, size, stamp)| {
                let result = digest(Path::new(path), *size, *stamp, p);
                p.done.fetch_add(1, Relaxed);
                (*id, result)
            })
            .collect();
        for (id, result) in results {
            if let Ok(h) = result {
                if add.execute(params![h, id])? == 0 {
                    mark.execute(params![h, id])?;
                }
            } else {
                p.skip()
            }
        }
    }
    drop(rows);
    drop(stmt);
    drop(add);
    drop(mark);
    db.execute_batch("DROP TABLE candidates; DROP TABLE hashes;")?;
    Ok(())
}
pub fn scan(
    db: &mut Connection,
    root: &Path,
    private: &Path,
    rules: &Rules,
    hashes: bool,
    p: &Progress,
) -> Result<()> {
    let m = verified(root)?;
    ensure!(
        m.is_dir()
            && !root.starts_with(private)
            && !crate::vault::reserved(root)
            && !root
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin")),
        "outsideVault"
    );
    fs::read_dir(root)?;
    let tx = db.transaction()?;
    tx.execute_batch("DROP INDEX parent; DROP INDEX by_path; DROP INDEX by_size; DROP INDEX by_kind; DROP INDEX by_hash; DELETE FROM files; DELETE FROM meta;")?;
    tx.execute("INSERT INTO files(id,parent,path,size,dir,kind,risk,stamp,access,ext,app) VALUES(1,0,?,0,1,'folder','red',0,0,'','')",[root.to_str()])?;
    let mut sizes = HashMap::from([(1u64, (0u64, 0u64))]);
    let mut order = vec![1];
    let (send, recv) = std::sync::mpsc::sync_channel(2048);
    let walker = Walker {
        seq: AtomicU64::new(2),
        p,
        private,
        tx: send,
    };
    std::thread::scope(|threads| -> Result<()> {
        threads.spawn(move || rayon::scope_fifo(|s| walker.walk(s, root.to_owned(), 1)));
        let mut insert=tx.prepare("INSERT INTO files(id,parent,path,size,stamp,access,dir,ext,kind,risk,app,canhash,created) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)")?;
        for Entry {
            parent,
            id,
            path,
            m,
        } in recv
        {
            p.check()?;
            let f = rules.analyze(&path, &m);
            let size = if m.is_dir() {
                order.push(id);
                sizes.insert(id, (parent, 0));
                0
            } else {
                m.len()
            };
            sizes.get_mut(&parent).unwrap().1 += size;
            insert.execute(params![
                id,
                parent,
                path.to_str(),
                size,
                m.last_write_time(),
                seconds(m.last_access_time()),
                m.is_dir(),
                if m.is_dir() {
                    String::new()
                } else {
                    path.extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                },
                f.kind,
                f.risk,
                f.app,
                f.hashable,
                m.creation_time()
            ])?;
            p.count.fetch_add(1, Relaxed);
            p.bytes.fetch_add(size, Relaxed);
        }
        Ok(())
    })?;
    p.phase.store(1, Relaxed);
    {
        let mut update = tx.prepare("UPDATE files SET size=? WHERE id=?")?;
        for id in order.into_iter().rev() {
            p.check()?;
            let (parent, size) = sizes.remove(&id).unwrap();
            if parent != 0 {
                sizes.get_mut(&parent).unwrap().1 += size;
            }
            update.execute(params![size, id])?;
        }
    }
    drop(sizes);
    tx.execute_batch(INDEX)?;
    p.check()?;
    if hashes {
        duplicates(&tx, p)?;
    }
    p.check()?;
    tx.execute(
        "INSERT INTO meta VALUES(?,?,?,?)",
        params![root.to_str(), now(), p.skipped.load(Relaxed), hashes],
    )?;
    tx.execute(
        "INSERT INTO history(time,action,path,size,n,detail) VALUES(?,'scan',?,?,?,?)",
        params![
            now(),
            root.to_str(),
            p.bytes.load(Relaxed),
            p.count.load(Relaxed),
            format!("skipped={}", p.skipped.load(Relaxed))
        ],
    )?;
    tx.commit()?;
    Ok(())
}
