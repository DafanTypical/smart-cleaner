#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod apps;
mod platform;
mod rules;
mod scan;
mod store;
#[cfg(test)]
mod tests;
mod vault;
use anyhow::{ensure, Result};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
#[derive(Default)]
struct Gate {
    busy: bool,
    scan: Option<Arc<scan::Progress>>,
    revision: u64,
    preview: Option<u64>,
    permanent: bool,
}
struct State {
    dir: PathBuf,
    catalog: apps::Catalog,
    gate: Mutex<Gate>,
    _lock: std::fs::File,
}
fn open(dir: &Path) -> Result<Connection> {
    let db = Connection::open(dir.join("index.db"))?;
    db.busy_timeout(std::time::Duration::from_secs(4))?;
    db.execute_batch("PRAGMA cache_size=-12000;PRAGMA temp_store=FILE;PRAGMA synchronous=NORMAL;")?;
    db.create_scalar_function(
        "fold",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC
            | rusqlite::functions::FunctionFlags::SQLITE_UTF8,
        |ctx| Ok(ctx.get::<String>(0)?.to_lowercase()),
    )?;
    Ok(db)
}
impl State {
    fn rules(&self) -> rules::Rules {
        rules::Rules::new(&self.catalog.read().unwrap(), &self.dir)
    }
    fn handle(&self, op: &str, a: Value) -> Result<Value> {
        match op {
            "language" => return Ok(json!(platform::language())),
            "drives" => return Ok(json!(platform::drives())),
            "pick" => return Ok(json!(platform::folder()?)),
            "system" => {
                platform::system(a["action"].as_str().unwrap_or(""))?;
                return Ok(Value::Null);
            }
            "progress" | "stop" => {
                let gate = self.gate.lock().unwrap();
                if let Some(p) = &gate.scan {
                    if op == "stop" {
                        p.cancel.store(true, Ordering::Relaxed);
                    }
                    return Ok(p.view());
                }
                return Ok(Value::Null);
            }
            _ => (),
        }
        let mut db = open(&self.dir)?;
        match op {
            "vault" | "purge" | "restore" | "retention" | "folderVault" => {
                let mut gate = self.gate.lock().unwrap();
                ensure!(!gate.busy, "busy");
                if op != "vault" {
                    gate.preview = None;
                    gate.revision += 1;
                }
                gate.busy = true;
                drop(gate);
                let result = vault::handle(&db, &self.dir, op, &a, &self.rules());
                self.gate.lock().unwrap().busy = false;
                result
            }
            "summary" => store::summary(&db),
            "page" => store::page(&db, &a),
            "apps" => Ok(json!(apps::list(
                &self.dir.join("usage.db"),
                &self.catalog.read().unwrap(),
                &db
            )?)),
            "refresh" => {
                let mut all = apps::inventory();
                all.extend(apps::packages());
                *self.catalog.write().unwrap() = all;
                Ok(Value::Null)
            }
            "uninstall" => {
                ensure!(a["confirmed"] == true, "confirm");
                apps::uninstall(
                    a["id"].as_str().unwrap_or(""),
                    a["path"].as_str().unwrap_or(""),
                )?;
                Ok(Value::Null)
            }
            "show" => {
                let path: String = db.query_row(
                    "SELECT path FROM files WHERE id=?",
                    [a["id"].as_i64()],
                    |r| r.get(0),
                )?;
                platform::reveal(Path::new(&path))?;
                Ok(Value::Null)
            }
            "scan" | "clean" | "preview" | "select" => {
                let mut gate = self.gate.lock().unwrap();
                ensure!(!gate.busy, "busy");
                let permanent = a["permanent"] == true;
                if op == "clean" {
                    ensure!(
                        permanent == gate.permanent
                            && (!permanent || a["permanentConfirmed"] == true),
                        "confirmPermanent"
                    );
                    ensure!(
                        a["confirmed"] == true
                            && gate.preview.take() == Some(gate.revision)
                            && a["revision"].as_u64() == Some(gate.revision),
                        "reviewAgain"
                    );
                }
                if op == "preview" {
                    let s = store::selection(&db)?;
                    ensure!(s["count"] != 0, "empty");
                    gate.permanent = permanent;
                    gate.preview = Some(gate.revision);
                    return Ok(json!({"selection":s,"revision":gate.revision}));
                }
                gate.revision += 1;
                gate.preview = None;
                if op == "select" {
                    return store::select(&db, &a);
                }
                let p = Arc::new(scan::Progress::default());
                gate.busy = true;
                if op == "scan" {
                    gate.scan = Some(p.clone())
                }
                drop(gate);
                let result = if op == "scan" {
                    let root = Path::new(a["root"].as_str().unwrap_or(""));
                    scan::scan(
                        &mut db,
                        root,
                        &self.dir,
                        &self.rules(),
                        a["hashes"] == true,
                        &p,
                    )
                    .map(|_| p.view())
                } else {
                    let fresh = apps::inventory();
                    vault::clean(
                        &db,
                        &self.dir,
                        &rules::Rules::new(&fresh, &self.dir),
                        permanent,
                    )
                };
                let mut gate = self.gate.lock().unwrap();
                gate.busy = false;
                gate.scan = None;
                result
            }
            _ => anyhow::bail!("unknownCommand"),
        }
    }
}
#[tauri::command]
async fn task(
    state: tauri::State<'_, Arc<State>>,
    op: String,
    args: Value,
) -> Result<Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.handle(&op, args).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}
fn main() {
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 6)))
        .build_global();
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let lock = match std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(dir.join("instance.lock"))
            {
                Ok(f) => f,
                Err(e) if e.raw_os_error() == Some(32) => {
                    app.handle().exit(0);
                    return Ok(());
                }
                Err(e) => return Err(e.into()),
            };
            let db = open(&dir)?;
            scan::init(&db)?;
            let catalog: apps::Catalog = Arc::new(std::sync::RwLock::new(apps::inventory()));
            let state = Arc::new(State {
                dir: dir.clone(),
                catalog: catalog.clone(),
                gate: Mutex::default(),
                _lock: lock,
            });
            app.manage(state.clone());
            std::thread::spawn(move || loop {
                let run = if let Ok(mut g) = state.gate.lock() {
                    if g.busy {
                        false
                    } else {
                        g.busy = true;
                        true
                    }
                } else {
                    return;
                };
                if run {
                    let _ = (|| -> Result<()> {
                        let db = open(&state.dir)?;
                        db.execute_batch("PRAGMA synchronous=FULL;")?;
                        vault::recover(&db, &state.dir)?;
                        vault::expire(&db, &state.dir).map(|_| ())
                    })();
                    state.gate.lock().unwrap().busy = false;
                }
                std::thread::sleep(std::time::Duration::from_secs(if run { 3600 } else { 30 }));
            });
            std::thread::spawn(move || {
                let _ = apps::monitor(dir.join("usage.db"), catalog);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![task])
        .run(tauri::generate_context!())
        .expect("Smart Cleaner");
}
