use crate::{
    platform::verified,
    rules::Rules,
    scan::{digest, Progress},
};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use std::{
    os::windows::{fs::MetadataExt, io::AsRawHandle},
    path::Path,
};
use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};

const ELIGIBLE:&str="dir=0 AND risk IN ('green','yellow') AND keeper=0 AND kind IN ('temp','cache','installer','logs')";
const JUNK: &str =
    "(kind IN ('temp','cache','installer','logs','large','remnant') OR hash IS NOT NULL)";
pub fn summary(db: &Connection) -> Result<Value> {
    let meta=db.query_row("SELECT root,time,skipped,hashes FROM meta",[],|r|Ok(json!({"root":r.get::<_,String>(0)?,"time":r.get::<_,i64>(1)?,"skipped":r.get::<_,i64>(2)?,"hashes":r.get::<_,bool>(3)?}))).optional()?;
    let mut groups = vec![];
    let mut q=db.prepare(&format!("SELECT kind,count(*),sum(size),sum(CASE WHEN {ELIGIBLE} THEN size ELSE 0 END),sum(CASE WHEN {ELIGIBLE} THEN 1 ELSE 0 END) FROM files WHERE kind IN ('temp','cache','installer','logs','large','remnant') GROUP BY kind UNION ALL SELECT 'dupes',count(*),coalesce(sum(size),0),0,0 FROM files WHERE hash IS NOT NULL AND keeper=0"))?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        groups.push(json!({"kind":r.get::<_,String>(0)?,"count":r.get::<_,i64>(1)?,"size":r.get::<_,i64>(2)?,"allowed":r.get::<_,i64>(3)?,"available":r.get::<_,i64>(4)?}));
    }
    let (size, n) = db.query_row(
        "SELECT coalesce(sum(size),0),count(*) FROM files WHERE dir=0",
        [],
        |r| Ok((r.get::<_, u64>(0)?, r.get::<_, u64>(1)?)),
    )?;
    let mut q = db
        .prepare("SELECT time,action,path,size,n,detail FROM history ORDER BY id DESC LIMIT 250")?;
    let history=q.query_map([],|r|Ok(json!({"time":r.get::<_,i64>(0)?,"action":r.get::<_,String>(1)?,"path":r.get::<_,String>(2)?,"size":r.get::<_,i64>(3)?,"count":r.get::<_,i64>(4)?,"detail":r.get::<_,String>(5)?})))?.collect::<Result<Vec<_>,_>>()?;
    Ok(json!({"meta":meta,"groups":groups,"size":size,"count":n,"history":history}))
}
fn entry(r: &Row) -> rusqlite::Result<Value> {
    let path: String = r.get(2)?;
    Ok(
        json!({"id":r.get::<_,i64>(0)?,"parent":r.get::<_,i64>(1)?,"path":path,"name":Path::new(&path).file_name().unwrap_or_default().to_string_lossy(),"size":r.get::<_,u64>(3)?,"time":r.get::<_,i64>(4)?/10000000-11644473600i64,"access":r.get::<_,i64>(5)?,"dir":r.get::<_,bool>(6)?,"ext":r.get::<_,String>(7)?,"kind":r.get::<_,String>(8)?,"risk":r.get::<_,String>(9)?,"app":r.get::<_,String>(10)?,"hash":r.get::<_,Option<String>>(12)?,"keeper":r.get::<_,bool>(13)?,"selected":r.get::<_,bool>(14)?,"eligible":r.get::<_,bool>(16)?}),
    )
}
pub fn page(db: &Connection, a: &Value) -> Result<Value> {
    let parent = a["parent"].as_i64().unwrap_or(1);
    let kind = a["kind"].as_str().unwrap_or("");
    let needle = a["search"].as_str().unwrap_or("").trim().to_lowercase();
    let risk = a["risk"].as_str().unwrap_or("");
    let mut filter = if a["preview"] == true {
        "selected=1".into()
    } else if kind == "dupes" {
        "hash IS NOT NULL".into()
    } else if kind == "junk" {
        JUNK.into()
    } else if kind == "allowed" {
        ELIGIBLE.into()
    } else if !kind.is_empty() {
        "kind=:kind".replace(":kind", "?1")
    } else if needle.is_empty() && risk.is_empty() {
        format!("parent={parent}")
    } else {
        "id>1".into()
    };
    if !needle.is_empty() {
        filter.push_str(" AND instr(fold(path),?2)>0")
    }
    if !risk.is_empty() {
        filter.push_str(" AND risk=?3")
    }
    filter.push_str(" AND ?1 IS NOT NULL AND ?2 IS NOT NULL AND ?3 IS NOT NULL");
    let args = params![kind, needle, risk];
    let order = match a["sort"].as_str() {
        Some("type") => "ext",
        Some("time") => "stamp",
        Some("name") => "path",
        Some("hash") => "hash",
        _ => "size",
    };
    let direction = if a["asc"] == true { "ASC" } else { "DESC" };
    let offset = a["offset"].as_u64().unwrap_or(0);
    let count: i64 = db.query_row(
        &format!("SELECT count(*) FROM files WHERE {filter}"),
        args,
        |r| r.get(0),
    )?;
    let mut stmt=db.prepare(&format!("SELECT *,({ELIGIBLE}) FROM files WHERE {filter} ORDER BY {order} {direction},id LIMIT 100 OFFSET {offset}"))?;
    let items = stmt
        .query_map(args, entry)?
        .collect::<Result<Vec<_>, _>>()?;
    let mut crumbs = vec![];
    let mut id = parent;
    while id > 0 && crumbs.len() < 512 {
        let Some((next, path, size)) = db
            .query_row("SELECT parent,path,size FROM files WHERE id=?", [id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, u64>(2)?,
                ))
            })
            .optional()?
        else {
            break;
        };
        crumbs.push(json!({"id":id,"path":path,"size":size}));
        id = next;
    }
    crumbs.reverse();
    Ok(json!({"items":items,"count":count,"crumbs":crumbs,"selection":selection(db)?}))
}
pub fn selection(db: &Connection) -> Result<Value> {
    Ok(db.query_row(
        "SELECT count(*),coalesce(sum(size),0) FROM files WHERE selected=1",
        [],
        |r| Ok(json!({"count":r.get::<_,i64>(0)?,"size":r.get::<_,i64>(1)?})),
    )?)
}
pub fn select(db: &Connection, a: &Value) -> Result<Value> {
    let value = a["value"] == true;
    if let Some(id) = a["id"].as_i64() {
        ensure!(
            db.execute(
                &format!("UPDATE files SET selected=? WHERE id=? AND {ELIGIBLE}"),
                params![value, id]
            )? == 1,
            "blocked"
        );
    } else if let Some(kind) = a["kind"].as_str() {
        let filter = match kind {
            "all" => String::from("1"),
            "green" => String::from("risk='green'"),
            "dupes" => String::from("hash IS NOT NULL"),
            "temp" | "cache" | "installer" | "logs" => format!("kind='{kind}'"),
            _ => anyhow::bail!("invalidCategory"),
        };
        db.execute(
            &format!("UPDATE files SET selected=? WHERE {ELIGIBLE} AND {filter}"),
            [value],
        )?;
    }
    selection(db)
}
pub fn validate(
    db: &Connection,
    id: i64,
    rules: &Rules,
) -> Result<(std::path::PathBuf, u64, u64, u64)> {
    let (path,size,stamp,kind,risk,hash,_parent,created)=db.query_row(&format!("SELECT path,size,stamp,kind,risk,hash,parent,created FROM files WHERE id=? AND {ELIGIBLE}"),[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,u64>(1)?,r.get::<_,u64>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,i64>(6)?,r.get::<_,u64>(7)?)))?;
    let p = Path::new(&path);
    ensure!(path.len() < 260, "tooLong");
    if let Some(h) = hash {
        let (other, n, t) = db.query_row(
            "SELECT path,size,stamp FROM files WHERE keeper=1 AND hash=?",
            [&h],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, u64>(1)?,
                    r.get::<_, u64>(2)?,
                ))
            },
        )?;
        let progress = Progress::default();
        ensure!(
            other != path
                && digest(Path::new(&other), n, t, &progress)? == h
                && digest(p, size, stamp, &progress)? == h,
            "changedCopy"
        );
    }
    let m = verified(p)?;
    let f = rules.analyze(p, &m);
    ensure!(
        m.is_file()
            && m.len() == size
            && m.last_write_time() == stamp
            && m.creation_time() == created
            && kind == f.kind
            && risk == f.risk
            && matches!(f.risk, "green" | "yellow"),
        "changedBlocked"
    );
    {
        let file = std::fs::File::open(p)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe {
            GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info)?;
        }
        ensure!(
            info.nNumberOfLinks == 1 && info.dwFileAttributes & (0x400 | 0x10 | 0x04 | 0x01) == 0,
            "unsafeFile"
        );
    }
    Ok((p.to_owned(), size, created, stamp))
}
