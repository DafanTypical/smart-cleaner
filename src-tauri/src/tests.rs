use super::*;
use std::{
    fs::{self, File, FileTimes},
    time::Duration,
};

fn sample(root: &Path, name: &str, contents: &str) -> Result<PathBuf> {
    let path = root.join(name);
    fs::write(&path, contents)?;
    let old = SystemTime::now() - Duration::from_secs(120 * 86400);
    File::options()
        .write(true)
        .open(&path)?
        .set_times(FileTimes::new().set_modified(old).set_accessed(old))?;
    Ok(path)
}
fn fixture() -> Result<(State, PathBuf)> {
    let root = std::env::temp_dir().join(format!(
        "SmartCleaner-Test-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::create_dir(&root)?;
    let dir = root.join("private");
    fs::create_dir(&dir)?;
    scan::init(&open(&dir)?)?;
    let lock = File::create(dir.join("lock"))?;
    Ok((
        State {
            dir,
            catalog: Default::default(),
            gate: Default::default(),
            _lock: lock,
        },
        root,
    ))
}
#[test]
fn guards_and_cache() -> Result<()> {
    let (s, root) = fixture()?;
    let sub = root.join("Папка");
    fs::create_dir(&sub)?;
    let file = sample(&sub, "Копия.tmp", "1234")?;
    sample(&root, "same.tmp", "1234")?;
    sample(&root, "diff.tmp", "4567")?;
    sample(&root, "protected.docx", "doc")?;
    let link = root.join("jump");
    let linked = std::os::windows::fs::symlink_dir(&sub, &link).is_ok();
    if linked {
        assert!(platform::verified(&link.join("Копия.tmp")).is_err());
    }
    s.handle("scan", json!({"root":root,"hashes":true}))?;
    let q = |v| s.handle("page", v);
    assert_eq!(s.handle("summary", json!({}))?["size"], 15);
    assert_eq!(q(json!({"kind":"dupes"}))?["count"], 2);
    assert_eq!(q(json!({"search":"КОПИЯ"}))?["count"], 1);
    assert_eq!(q(json!({"risk":"red"}))?["count"], 1);
    assert_eq!(
        q(json!({"search":"Папка","sort":"name","asc":true}))?["items"][0]["size"],
        4
    );
    let protected = q(json!({"risk":"red"}))?["items"][0]["id"].clone();
    assert!(s
        .handle("select", json!({"id":protected,"value":true}))
        .is_err());
    let p = scan::Progress::default();
    p.cancel.store(true, Ordering::Relaxed);
    assert!(scan::scan(&mut open(&s.dir)?, &root, &s.dir, &s.rules(), false, &p).is_err());
    assert_eq!(q(json!({"kind":"dupes"}))?["count"], 2);
    assert!(file.exists());
    Ok(())
}
#[test]
fn safe_delete_only_test_files() -> Result<()> {
    let (s, root) = fixture()?;
    let file = sample(&root, "recycle.tmp", "smart cleaner recycle test")?;
    let changed = sample(&root, "changed.tmp", "sample")?;
    let keep = sample(&root, "private.pdf", "sample pdf")?;
    s.handle("scan", json!({"root":root,"hashes":false}))?;
    assert_eq!(
        s.handle("select", json!({"kind":"green","value":true}))?["count"],
        2
    );
    assert!(s.handle("clean", json!({"confirmed":true})).is_err());
    let rev = s.handle("preview", json!({}))?["revision"].clone();
    assert!(s.handle("clean", json!({"revision":rev})).is_err());
    fs::write(&changed, "changed after preview")?;
    let result = s.handle("clean", json!({"confirmed":true,"revision":rev}))?;
    assert_eq!(result["count"], 1, "{result}");
    assert_eq!(result["failed"], 1);
    assert!(!file.exists() && changed.exists() && keep.exists());
    assert!(s
        .handle("clean", json!({"confirmed":true,"revision":rev}))
        .is_err());
    assert_eq!(
        s.handle("summary", json!({}))?["history"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    Ok(())
}
#[test]
fn pagination_selection_and_new_scan() -> Result<()> {
    let (s, root) = fixture()?;
    for i in 0..108 {
        sample(&root, &format!("part-{i:03}.tmp"), &"x".repeat(1 + i))?;
    }
    s.handle("scan", json!({"root":root}))?;
    let page = s.handle(
        "page",
        json!({"kind":"temp","risk":"green","offset":100,"sort":"size","asc":true}),
    )?;
    assert_eq!(page["count"], 108);
    assert_eq!(page["items"].as_array().unwrap().len(), 8);
    assert_eq!(page["items"][0]["size"], 101);
    let chosen = s.handle("select", json!({"kind":"temp","value":true}))?;
    assert_eq!(chosen["size"], 5886);
    let rev = s.handle("preview", json!({}))?["revision"].clone();
    let list = s.handle("page", json!({"preview":true}))?;
    assert_eq!(list["count"], 108);
    s.handle("select", json!({"id":list["items"][0]["id"],"value":false}))?;
    assert!(s
        .handle("clean", json!({"confirmed":true,"revision":rev}))
        .is_err());
    s.handle("scan", json!({"root":root}))?;
    assert_eq!(s.handle("page", json!({"preview":true}))?["count"], 0);
    Ok(())
}
#[test]
fn protect_personal_and_recent_files() -> Result<()> {
    let (s, root) = fixture()?;
    let docs = root.join("Documents");
    fs::create_dir(&docs)?;
    sample(&docs, "private.tmp", "data")?;
    fs::write(root.join("active.tmp"), "data")?;
    s.handle("scan", json!({"root":root}))?;
    assert_eq!(s.handle("page", json!({"kind":"allowed"}))?["count"], 0);
    assert!(s.handle("preview", json!({})).is_err());
    assert!(platform::verified(Path::new(r"C:\Temp\..\Windows")).is_err());
    Ok(())
}

fn vault_ids(s: &State) -> Result<Vec<i64>> {
    Ok(s.handle("vault", json!({}))?["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_i64().unwrap())
        .collect())
}
fn cleanup(s: &State, root: &Path, permanent: bool) -> Result<Value> {
    s.handle("scan", json!({"root":root}))?;
    s.handle("select", json!({"kind":"green","value":true}))?;
    let rev = s.handle("preview", json!({"permanent":permanent}))?["revision"].clone();
    if permanent {
        assert!(s
            .handle(
                "clean",
                json!({"revision":rev,"confirmed":true,"permanent":true})
            )
            .is_err());
        assert!(s
            .handle("clean", json!({"revision":rev,"confirmed":true}))
            .is_err());
    }
    s.handle("clean",json!({"revision":rev,"confirmed":true,"permanent":permanent,"permanentConfirmed":permanent}))
}
#[test]
fn restore_bulk_collision_and_exclusion() -> Result<()> {
    let (s, root) = fixture()?;
    let one = sample(&root, "first.tmp", "original")?;
    let two = sample(&root, "second.tmp", "second")?;
    let stamp = one.metadata()?.modified()?;
    let res = cleanup(&s, &root, false)?;
    assert_eq!(res["count"], 2, "{res}");
    assert_eq!(res["freed"], 0);
    let ids = vault_ids(&s)?;
    assert_eq!(ids.len(), 2);
    assert!(!one.exists() && !two.exists());
    let private = fs::read_dir(&s.dir)?
        .flatten()
        .map(|f| f.path())
        .find(|f| vault::reserved(f))
        .unwrap();
    assert!(s.handle("scan", json!({"root":private})).is_err());
    fs::write(&one, "conflict")?;
    let res = s.handle("restore", json!({"ids":ids}))?;
    assert_eq!(res["count"], 2, "{res}");
    assert_eq!(fs::read_to_string(&one)?, "conflict");
    let restored = root.join("first (1).tmp");
    assert_eq!(fs::read_to_string(&restored)?, "original");
    assert_eq!(restored.metadata()?.modified()?, stamp);
    assert_eq!(fs::read_to_string(&two)?, "second");
    assert!(vault_ids(&s)?.is_empty());
    Ok(())
}
#[test]
fn permanent_confirmation_and_expiry() -> Result<()> {
    let (s, root) = fixture()?;
    let a = sample(&root, "confirmed.tmp", "a")?;
    let res = cleanup(&s, &root, true)?;
    assert_eq!(res["count"], 1, "{res}");
    assert!(!a.exists());
    sample(&root, "expired.tmp", "expired")?;
    sample(&root, "recent.tmp", "recent")?;
    cleanup(&s, &root, false)?;
    let ids = vault_ids(&s)?;
    assert_eq!(ids.len(), 2);
    assert!(s.handle("purge", json!({"ids":ids})).is_err());
    let db = open(&s.dir)?;
    db.execute(
        "UPDATE vault SET added=? WHERE id=?",
        rusqlite::params![now() - 8 * 86400, ids[0]],
    )?;
    vault::expire(&db, &s.dir)?;
    assert_eq!(vault_ids(&s)?.len(), 2);
    for days in [30, 14, 7] {
        s.handle("retention", json!({"days":days,"confirmed":true}))?;
        assert_eq!(vault_ids(&s)?.len(), if days == 7 { 1 } else { 2 });
    }
    let res = s.handle("purge", json!({"ids":[ids[1]],"permanentConfirmed":true}))?;
    assert_eq!(res["count"], 1, "{res}");
    assert!(vault_ids(&s)?.is_empty());
    Ok(())
}
#[test]
fn folder_restore_and_purge() -> Result<()> {
    let (s, root) = fixture()?;
    let folder = root.join("workspace");
    let sub = folder.join("nested");
    fs::create_dir_all(&sub)?;
    sample(&sub, "data.tmp", "body")?;
    let put = || -> Result<()> {
        s.handle("scan", json!({"root":root}))?;
        let id = s.handle("page", json!({}))?["items"][0]["id"].clone();
        s.handle(
            "folderVault",
            json!({"id":id,"path":folder,"confirmed":true}),
        )?;
        Ok(())
    };
    put()?;
    let ids = vault_ids(&s)?;
    assert!(!folder.exists());
    let res = s.handle("restore", json!({"ids":ids}))?;
    assert_eq!(res["count"], 1, "{res}");
    assert_eq!(fs::read_to_string(sub.join("data.tmp"))?, "body");
    put()?;
    let res = s.handle(
        "purge",
        json!({"ids":vault_ids(&s)?,"permanentConfirmed":true}),
    )?;
    assert_eq!(res["count"], 1, "{res}");
    fs::create_dir_all(&sub)?;
    sample(&sub, "personal.docx", "keep")?;
    assert!(put().is_err());
    assert!(sub.join("personal.docx").exists());
    Ok(())
}
#[test]
fn interrupted_move_and_restore() -> Result<()> {
    let (s, root) = fixture()?;
    let test = sample(&root, "recover.tmp", "sample")?;
    cleanup(&s, &root, false)?;
    let db = open(&s.dir)?;
    db.execute("UPDATE vault SET state='moving'", [])?;
    vault::recover(&db, &s.dir)?;
    assert_eq!(vault_ids(&s)?.len(), 1);
    db.execute("UPDATE vault SET state='restoring'", [])?;
    vault::recover(&db, &s.dir)?;
    let res = s.handle("restore", json!({"ids":vault_ids(&s)?}))?;
    assert_eq!(res["count"], 1, "{res}");
    assert!(test.exists());
    Ok(())
}
#[test]
fn modified_vault_entry_cannot_be_purged() -> Result<()> {
    let (s, root) = fixture()?;
    sample(&root, "original.tmp", "original")?;
    let res = cleanup(&s, &root, false)?;
    assert_eq!(res["count"], 1);
    let ids = vault_ids(&s)?;
    let private = fs::read_dir(&s.dir)?
        .flatten()
        .map(|f| f.path())
        .find(|f| vault::reserved(f))
        .unwrap();
    let stored = fs::read_dir(private)?.next().unwrap()?.path();
    fs::write(&stored, "new content, not the selected item")?;
    let res = s.handle("purge", json!({"ids":ids,"permanentConfirmed":true}))?;
    assert_eq!(res["failed"], 1);
    assert!(stored.exists());
    assert_eq!(vault_ids(&s)?.len(), 1);
    assert!(s.handle("retention", json!({"days":7})).is_err());
    assert!(s
        .handle("retention", json!({"days":1,"confirmed":true}))
        .is_err());
    Ok(())
}
#[test]
fn selected_purge_and_missing_parent_restore() -> Result<()> {
    let (s, root) = fixture()?;
    let sub = root.join("folder");
    fs::create_dir(&sub)?;
    sample(&sub, "one.tmp", "test A")?;
    sample(&sub, "two.tmp", "test B")?;
    let res = cleanup(&s, &root, false)?;
    assert_eq!(res["count"], 2);
    let items = vault_ids(&s)?;
    let res = s.handle(
        "purge",
        json!({"ids":[items[0],items[0]],"permanentConfirmed":true}),
    )?;
    assert_eq!(res["count"], 1);
    assert_eq!(vault_ids(&s)?.len(), 1);
    fs::rename(&sub, root.join("empty-old"))?;
    let res = s.handle("restore", json!({"ids":[items[1]]}))?;
    assert_eq!(res["count"], 1);
    assert_eq!(fs::read_dir(&sub)?.count(), 1);
    Ok(())
}
