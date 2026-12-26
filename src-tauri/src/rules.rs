use crate::{
    apps::{lower, App},
    now,
    platform::known,
};
use std::{collections::HashMap, fs::Metadata, os::windows::fs::MetadataExt, path::Path};
use windows::Win32::UI::Shell::*;

pub struct Rules {
    temp: String,
    custom_temp: String,
    local: String,
    download: String,
    personal: Vec<String>,
    installed: HashMap<String, String>,
    names: Vec<String>,
    protected: Vec<String>,
    roaming: String,
}
#[derive(Debug)]
pub struct Finding {
    pub kind: &'static str,
    pub risk: &'static str,
    pub app: String,
    pub hashable: bool,
}
pub fn seconds(t: u64) -> i64 {
    (t / 10_000_000) as i64 - 11644473600
}
fn under(path: &str, root: &str) -> bool {
    !root.is_empty()
        && path
            .strip_prefix(root)
            .is_some_and(|s| s.is_empty() || s.starts_with('\\'))
}
fn chromium_entry(file: &str) -> bool {
    file.is_ascii()
        && file.len() == 18
        && file[..16].bytes().all(|c| c.is_ascii_hexdigit())
        && matches!(&file[16..], "_0" | "_1" | "_s")
}
impl Rules {
    pub fn new(programs: &[App], private: &Path) -> Self {
        let dir = |id| known(&id).map(|p| lower(&p)).unwrap_or_default();
        let local = dir(FOLDERID_LocalAppData);
        let temp = if local.is_empty() {
            String::new()
        } else {
            format!(r"{local}\temp")
        };
        let mut protected = vec![
            lower(private),
            dir(FOLDERID_Windows),
            dir(FOLDERID_ProgramData),
            dir(FOLDERID_ProgramFiles),
            dir(FOLDERID_ProgramFilesX86),
        ];
        if let Ok(exe) = std::env::current_exe() {
            protected.push(lower(&exe))
        }
        Self {
            temp,
            custom_temp: {
                let p = std::env::temp_dir();
                if p.file_name().is_some_and(|n| {
                    n.eq_ignore_ascii_case("temp") || n.eq_ignore_ascii_case("tmp")
                }) {
                    lower(&p).trim_end_matches('\\').to_owned()
                } else {
                    String::new()
                }
            },
            local,
            roaming: dir(FOLDERID_RoamingAppData),
            download: dir(FOLDERID_Downloads),
            personal: [
                FOLDERID_Desktop,
                FOLDERID_Documents,
                FOLDERID_Pictures,
                FOLDERID_Music,
                FOLDERID_Videos,
                FOLDERID_OneDrive,
                FOLDERID_Favorites,
                FOLDERID_SavedGames,
            ]
            .map(dir)
            .to_vec(),
            installed: programs
                .iter()
                .filter(|a| !a.dir.is_empty())
                .map(|a| (a.dir.clone(), a.name.clone()))
                .collect(),
            names: programs.iter().map(|a| a.name.to_lowercase()).collect(),
            protected,
        }
    }
    pub fn analyze(&self, path: &Path, m: &Metadata) -> Finding {
        let p = lower(path);
        let ext = Path::new(&p)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let rel = p.get(3..).unwrap_or("");
        let age = (now() - seconds(m.last_write_time())) / 86400;
        let access = (now() - seconds(m.last_access_time())) / 86400;
        let dir = m.is_dir();
        let sys = self.protected.iter().any(|r| under(&p, r))
            || matches!(
                rel.split('\\').next().unwrap_or(""),
                "windows"
                    | "boot"
                    | "efi"
                    | "program files"
                    | "program files (x86)"
                    | "programdata"
                    | "system volume information"
                    | "recovery"
                    | "windows.old"
                    | "msocache"
                    | "config.msi"
                    | "windowsapps"
            )
            || m.file_attributes() & 4 != 0;
        let personal = self.personal.iter().any(|r| under(&p, r))
            || p.split('\\').any(|s| {
                matches!(
                    s,
                    "documents"
                        | "pictures"
                        | "desktop"
                        | "videos"
                        | "music"
                        | ".ssh"
                        | ".git"
                        | ".gnupg"
                        | "onedrive"
                        | "saved games"
                )
            })
            || matches!(
                ext,
                "doc"
                    | "docx"
                    | "xls"
                    | "xlsx"
                    | "ppt"
                    | "pptx"
                    | "pdf"
                    | "odt"
                    | "rtf"
                    | "txt"
                    | "md"
                    | "csv"
                    | "jpg"
                    | "png"
                    | "jpeg"
                    | "webp"
                    | "heic"
                    | "bmp"
                    | "psd"
                    | "mp3"
                    | "mp4"
                    | "mov"
                    | "mkv"
                    | "wav"
                    | "zip"
                    | "rar"
                    | "7z"
                    | "bak"
                    | "db"
                    | "sqlite"
                    | "pem"
                    | "key"
                    | "kdbx"
                    | "pst"
                    | "ost"
            );
        let installed = Path::new(&p)
            .ancestors()
            .filter_map(|a| a.to_str())
            .find_map(|a| self.installed.get(a));
        let mut app = installed
            .map(String::as_str)
            .unwrap_or(if sys { "Windows" } else { "" });
        let mut risk = "gray";
        let mut kind = if dir { "folder" } else { "other" };
        if !dir {
            if m.len() >= 512 << 20 && age >= 90 && access >= 90 {
                kind = "large";
            }
            if under(&p, &self.download)
                && matches!(ext, "msi" | "msix" | "appx" | "exe")
                && age >= 30
                && (ext != "exe"
                    || ["setup", "install"]
                        .iter()
                        .any(|s| p.rsplit('\\').next().unwrap_or("").contains(*s)))
            {
                kind = "installer";
                risk = "yellow";
            }
            if under(&p, &self.temp) || under(&p, &self.custom_temp) {
                kind = "temp";
                if ext == "tmp" && age >= 7 {
                    risk = "green"
                } else if matches!(ext, "tmp" | "etl" | "log" | "dmp") && age >= 2 {
                    risk = "yellow"
                }
            }
            if under(&p, &self.local) || under(&p, &self.roaming) {
                if ext == "log" && age >= 30 && p.contains(r"\logs\") {
                    kind = "logs";
                    risk = "yellow"
                }
                if let Some(rest) = p.strip_prefix(&self.roaming) {
                    for (prefix, name) in [
                        (r"\code\cache\cache_data\", "Visual Studio Code"),
                        (r"\discord\cache\cache_data\", "Discord"),
                        (r"\slack\cache\cache_data\", "Slack"),
                        (r"\cursor\cache\cache_data\", "Cursor"),
                    ] {
                        if let Some(filename) = rest.strip_prefix(prefix) {
                            kind = "cache";
                            app = name;
                            if age >= 2 && chromium_entry(filename) {
                                risk = "green";
                            }
                        }
                    }
                }
                if let Some(rest) = p.strip_prefix(&self.local) {
                    for (prefix, name) in [
                        (r"\google\chrome\user data\", "Google Chrome"),
                        (r"\microsoft\edge\user data\", "Microsoft Edge"),
                        (r"\bravesoftware\brave-browser\user data\", "Brave"),
                    ] {
                        if let Some((profile, tail)) =
                            rest.strip_prefix(prefix).and_then(|s| s.split_once('\\'))
                        {
                            if (profile == "default" || profile.starts_with("profile "))
                                && tail.starts_with(r"cache\cache_data\")
                            {
                                app = name;
                                kind = "cache";
                                if age >= 2 && chromium_entry(&tail[r"cache\cache_data\".len()..]) {
                                    risk = "green"
                                }
                            }
                        }
                    }
                    if rest.starts_with(r"\mozilla\firefox\profiles\")
                        && rest.contains(r"\cache2\entries\")
                    {
                        app = "Mozilla Firefox";
                        kind = "cache";
                        if age >= 2
                            && ext.is_empty()
                            && rest.rsplit('\\').next().is_some_and(|s| {
                                s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit())
                            })
                        {
                            risk = "green"
                        }
                    }
                }
            }
        } else if installed.is_none()
            && !self.names.is_empty()
            && age >= 90
            && m.last_access_time() > 0
            && access >= 90
            && [&self.local, &self.roaming]
                .iter()
                .any(|root| path.parent().is_some_and(|x| lower(x) == **root))
        {
            let name = p.rsplit('\\').next().unwrap_or("");
            if name.len() >= 4
                && !matches!(
                    name,
                    "microsoft"
                        | "windows"
                        | "packages"
                        | "temp"
                        | "programs"
                        | "google"
                        | "mozilla"
                        | "connecteddevicesplatform"
                        | "fonts"
                )
                && !self.names.iter().any(|s| s.contains(name))
                && !self.installed.keys().any(|s| under(s, &p))
            {
                kind = "remnant";
                risk = "yellow"
            }
        }
        if dir
            && risk == "gray"
            && [&self.temp, &self.custom_temp]
                .iter()
                .any(|root| p != **root && under(&p, root))
        {
            kind = "tempFolder";
            risk = "yellow";
        }
        if sys
            || installed.is_some()
            || personal
            || m.file_attributes() & 1 != 0
            || matches!(
                ext,
                "sys" | "dll" | "drv" | "reg" | "efi" | "lnk" | "ini" | "dat" | "vhd" | "vhdx"
            )
        {
            risk = "red";
            if matches!(kind, "folder" | "other" | "tempFolder") {
                kind = if installed.is_some() {
                    "program"
                } else if sys {
                    "system"
                } else if personal {
                    "personal"
                } else {
                    "protected"
                }
            }
        }
        Finding {
            kind,
            risk,
            app: app.into(),
            hashable: !dir && !sys && installed.is_none() && m.len() > 0,
        }
    }
}
