use crate::{
    now,
    platform::{command, system},
};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};
use windows::{
    core::PWSTR,
    Win32::{
        Foundation::CloseHandle,
        System::{Diagnostics::ToolHelp::*, Threading::*},
    },
};
use winreg::{enums::*, RegKey};

#[derive(Default, Clone)]
pub struct App {
    pub id: String,
    pub name: String,
    pub dir: String,
    exe: String,
    size: u64,
    date: String,
    msi: bool,
    uninstall_exe: Option<String>,
}
pub type Catalog = Arc<RwLock<Vec<App>>>;
pub fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}
fn guid(k: &str) -> bool {
    k.len() == 38
        && k.starts_with('{')
        && k.ends_with('}')
        && k.as_bytes()[1..37].iter().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                *c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
fn location(s: &str) -> String {
    let s = s
        .trim()
        .trim_matches('"')
        .trim_end_matches('\\')
        .to_lowercase();
    if s.as_bytes().get(1..3) == Some(b":\\") && s.matches('\\').count() >= 2 && !s.contains("..") {
        s
    } else {
        String::new()
    }
}
// Accept standalone registered uninstallers only. Never evaluate a command line.
fn uninstaller(s: &str, dir: &str, roots: &[String]) -> Option<String> {
    let path = location(s);
    if dir.is_empty()
        || path.contains('"')
        || !path.ends_with(".exe")
        || !roots.iter().any(|root| Path::new(dir).starts_with(root))
    {
        return None;
    }
    let p = Path::new(&path);
    let name = p.file_name()?.to_str()?;
    if p.parent()? != Path::new(dir) || !name.starts_with("unins") || name.contains([' ', '/']) {
        return None;
    }
    Some(path)
}
pub fn inventory() -> Vec<App> {
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86};
    let roots: Vec<_> = [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86]
        .iter()
        .filter_map(crate::platform::known)
        .map(|p| lower(&p))
        .collect();
    let mut list = vec![];
    let mut seen = HashSet::new();
    for (i, hive) in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
        .into_iter()
        .enumerate()
    {
        for mode in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let Ok(base) = RegKey::predef(hive).open_subkey_with_flags(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
                KEY_READ | mode,
            ) else {
                continue;
            };
            for key in base.enum_keys().flatten() {
                let Ok(sub) = base.open_subkey_with_flags(&key, KEY_READ | mode) else {
                    continue;
                };
                let string = |k: &str| sub.get_value::<String, _>(k).unwrap_or_default();
                let number = |k: &str| sub.get_value::<u32, _>(k).unwrap_or_default();
                let name = string("DisplayName");
                if name.trim().is_empty()
                    || number("SystemComponent") == 1
                    || !string("ParentKeyName").is_empty()
                    || !seen.insert((name.clone(), key.clone()))
                {
                    continue;
                }
                let dir = location(&string("InstallLocation"));
                let icon = string("DisplayIcon");
                let exe = location(icon.rsplit_once(',').map_or(&*icon, |(p, _)| p));
                let msi = number("WindowsInstaller") == 1 && guid(&key);
                list.push(App {
                    id: format!("{i}:{mode}:{key}"),
                    name,
                    uninstall_exe: if i == 0 && !msi {
                        uninstaller(&string("UninstallString"), &dir, &roots)
                    } else {
                        None
                    },
                    dir,
                    exe,
                    size: number("EstimatedSize") as u64 * 1024,
                    date: string("InstallDate"),
                    msi,
                });
            }
        }
    }
    list.sort_by_key(|a| std::cmp::Reverse(a.dir.len()));
    list
}
pub fn packages() -> Vec<App> {
    let Ok(result)=command(r"WindowsPowerShell\v1.0\powershell.exe").args(["-NoProfile","-NonInteractive","-Command",r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); @(Get-AppxPackage | Where-Object { !$_.IsFramework -and !$_.IsResourcePackage -and !$_.NonRemovable } | Select-Object Name,PackageFamilyName,InstallLocation) | ConvertTo-Json -Compress"#]).output() else{return vec![]};
    let entries: Vec<Value> = serde_json::from_slice(&result.stdout).unwrap_or_default();
    entries
        .iter()
        .filter_map(|v| {
            Some(App {
                id: format!("store:{}", v["PackageFamilyName"].as_str()?),
                dir: location(v["InstallLocation"].as_str()?),
                name: v["Name"].as_str()?.to_owned(),
                ..Default::default()
            })
        })
        .collect()
}
pub fn uninstall(id: &str, expected: &str) -> Result<()> {
    if id.starts_with("store:") {
        return system("apps");
    }
    let app = inventory()
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| anyhow::anyhow!("refreshPrograms"))?;
    if let Some(path) = &app.uninstall_exe {
        ensure!(
            path == expected && crate::platform::verified(Path::new(path))?.is_file(),
            "changedProgram"
        );
        std::process::Command::new(path)
            .current_dir(&app.dir)
            .spawn()?;
        return Ok(());
    }
    ensure!(app.msi, "useWindows");
    command("msiexec.exe")
        .args(["/x", id.rsplit(':').next().unwrap()])
        .spawn()?;
    Ok(())
}
fn running() -> Result<HashSet<String>> {
    let mut out = HashSet::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot, &mut entry);
        let mut buf = vec![0u16; 32768];
        while ok.is_ok() {
            if let Ok(h) = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                entry.th32ProcessID,
            ) {
                let mut size = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    h,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut size,
                )
                .is_ok()
                {
                    out.insert(String::from_utf16_lossy(&buf[..size as usize]).to_lowercase());
                }
                let _ = CloseHandle(h);
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        let _ = CloseHandle(snapshot);
    }
    Ok(out)
}
pub fn database(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS usage(id TEXT PRIMARY KEY,first INTEGER,last INTEGER,n INTEGER,samples INTEGER);")?;
    Ok(db)
}
pub fn monitor(path: PathBuf, catalog: Catalog) -> Result<()> {
    let mut db = database(&path)?;
    let mut prev = HashSet::new();
    for tick in 0u64.. {
        if tick % 30 == 0 {
            let mut all = inventory();
            all.extend(packages());
            *catalog.write().unwrap() = all;
        }
        if let Ok(processes) = running() {
            let mut current = HashSet::new();
            let dirs: HashSet<_> = processes
                .iter()
                .flat_map(|p| Path::new(p).ancestors().skip(1).map(lower))
                .collect();
            let tx = db.transaction()?;
            for a in catalog.read().unwrap().iter() {
                let active = (!a.dir.is_empty() && dirs.contains(&a.dir))
                    || (!a.exe.is_empty() && processes.contains(&a.exe));
                if active {
                    current.insert(a.id.clone());
                }
                let launch = active && !prev.contains(&a.id);
                tx.execute("INSERT INTO usage VALUES(?1,?2,?3,?4,1) ON CONFLICT(id) DO UPDATE SET last=max(last,excluded.last),n=n+excluded.n,samples=samples+1",params![a.id,now(),if launch{now()}else{0},launch])?;
            }
            tx.commit()?;
            prev = current;
        }
        std::thread::sleep(Duration::from_secs(30));
    }
    Ok(())
}
pub fn list(path: &Path, apps: &[App], scan: &Connection) -> Result<Vec<Value>> {
    let db = database(path)?;
    let mut q = db.prepare("SELECT * FROM usage")?;
    let stats = q
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ),
            ))
        })?
        .collect::<Result<HashMap<_, _>, _>>()?;
    let mut sizes = scan.prepare("SELECT size FROM files WHERE path=? COLLATE NOCASE AND dir=1")?;
    Ok(apps.iter().map(|a|{
 let (first,last,n,samples)=stats.get(&a.id).copied().unwrap_or_default();
 let observed=!a.dir.is_empty()||a.exe.ends_with(".exe");
 let measured=sizes.query_row([&a.dir],|r|r.get::<_,u64>(0)).ok().filter(|s|*s>0);
 json!({"id":a.id,"name":a.name,"dir":a.dir,"size":measured.unwrap_or(a.size),"measured":measured.is_some(),"date":a.date,"first":first,"last":last,"count":n,"observed":observed,"msi":a.msi,"uninstaller":a.uninstall_exe,"unused":observed&&samples>=2880&&now()-first.max(last)>90*86400})
 }).collect())
}
