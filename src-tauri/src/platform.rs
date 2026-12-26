use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{
    fs,
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::*,
    Win32::{
        Storage::FileSystem::*,
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

pub fn drives() -> Vec<Value> {
    let mut out = vec![];
    unsafe {
        let mask = GetLogicalDrives();
        for i in 0..26 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let path = format!("{}:\\", (65 + i) as u8 as char);
            let p = HSTRING::from(&path);
            let ty = GetDriveTypeW(&p);
            let (mut free, mut total, mut label) = (0, 0, [0u16; 261]);
            let mut bin = SHQUERYRBINFO {
                cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
                ..Default::default()
            };
            let local = matches!(ty, 2 | 3 | 6);
            let ready =
                local && GetDiskFreeSpaceExW(&p, None, Some(&mut total), Some(&mut free)).is_ok();
            let mut trash = None;
            if ready {
                let _ = GetVolumeInformationW(&p, Some(&mut label), None, None, None, None);
                if SHQueryRecycleBinW(&p, &mut bin).is_ok() {
                    let size = bin.i64Size;
                    let items = bin.i64NumItems;
                    trash = Some(json!({"size":size,"items":items}));
                }
            }
            out.push(json!({"path":path,"name":String::from_utf16_lossy(&label[..label.iter().position(|&x|x==0).unwrap_or(0)]),"ty":ty,"ready":ready,"total":total,"free":free,"trash":trash}));
        }
    }
    out
}

pub fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let ptr = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()?;
        let path = ptr.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(ptr.0.cast()));
        path
    }
}
pub fn verified(p: &Path) -> Result<fs::Metadata> {
    let raw = p.to_str().ok_or_else(|| anyhow::anyhow!("invalidName"))?;
    let b = raw.as_bytes();
    ensure!(
        b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && &b[1..3] == b":\\"
            && !raw[3..].contains([':', '/'])
            && raw[3..].split('\\').all(|x| !x.ends_with(['.', ' '])),
        "badPath"
    );
    ensure!(
        matches!(
            unsafe { GetDriveTypeW(&HSTRING::from(&raw[..3])) },
            2 | 3 | 6
        ),
        "localOnly"
    );
    let mut m = None;
    for a in p.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = fs::symlink_metadata(a)?;
        ensure!(
            meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) == 0,
            "noLinks"
        );
        m = Some(meta);
    }
    Ok(m.unwrap())
}
struct Apartment;
impl Apartment {
    fn open() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub fn folder() -> Result<Option<String>> {
    let _com = Apartment::open()?;
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_NOCHANGEDIR
                | FOS_NODEREFERENCELINKS,
        )?;
        if dialog.Show(None).is_err() {
            return Ok(None);
        }
        let ptr = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = ptr.to_string();
        CoTaskMemFree(Some(ptr.0.cast()));
        Ok(Some(path?))
    }
}
pub fn reveal(path: &Path) -> Result<()> {
    verified(path)?;
    let _com = Apartment::open()?;
    unsafe {
        let mut id = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut id, 0, None)?;
        let result = SHOpenFolderAndSelectItems(id, None, 0);
        CoTaskMemFree(Some(id.cast()));
        result?;
    }
    Ok(())
}
pub fn system(action: &str) -> Result<()> {
    let target = match action {
        "bin" => w!("shell:RecycleBinFolder"),
        "apps" => w!("ms-settings:appsfeatures"),
        _ => anyhow::bail!("badAction"),
    };
    unsafe {
        ensure!(
            ShellExecuteW(None, w!("open"), target, None, None, SW_SHOWNORMAL).0 as isize > 32,
            "openFailed"
        );
    }
    Ok(())
}
pub fn command(exe: &str) -> Command {
    let mut c = Command::new(known(&FOLDERID_System).expect("System32").join(exe));
    c.creation_flags(0x08000000);
    c
}

pub fn language() -> &'static str {
    if unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x03ff == 0x19 {
        "ru"
    } else {
        "en"
    }
}
