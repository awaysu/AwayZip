//! 檔案總管右鍵選單的安裝與移除。
//!
//! * Windows：註冊 `AwayZipShell.dll`（IContextMenu 殼層擴充），選單文字可動態顯示檔名。
//!   只寫入目前使用者（HKCU），不需要系統管理員權限。
//! * Linux：Nautilus（GNOME）、Nemo（Cinnamon）、Dolphin（KDE）。
//! * macOS：Finder 快速動作（~/Library/Services）。

use crate::i18n::tr;
/// 殼層擴充的 CLSID，必須與 shell_ext/src/lib.rs 相同。
/// 右鍵選單文字（壓縮、壓縮成 zip、解壓縮、解壓縮到這）。Linux／macOS 安裝時寫入檔案。
#[allow(dead_code)]
fn labels(en: bool) -> [&'static str; 4] {
    if en {
        ["Compress with AwayZip…", "Compress to zip with AwayZip", "Extract with AwayZip…", "Extract here with AwayZip"]
    } else {
        ["用AwayZip壓縮", "用AwayZip壓縮成 zip", "用AwayZip解壓縮", "用AwayZip解壓縮到這"]
    }
}

#[cfg(windows)]
pub const CLSID: &str = "{6B1D2F4A-8C3E-4E5B-9A7D-2F1C0B9E8A31}";

#[allow(dead_code)]
pub const ARCHIVE_EXTS: &[&str] =
    &["zip", "7z", "001", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "tbz", "xz", "txz", "zst", "tzst", "iso", "jar", "apk"];

fn exe_path() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    use super::*;
    use winreg::RegKey;
    use winreg::enums::*;

    const HANDLER_KEYS: [&str; 3] = [
        r"Software\Classes\*\shellex\ContextMenuHandlers\AwayZip",
        r"Software\Classes\Directory\shellex\ContextMenuHandlers\AwayZip",
        r"Software\Classes\Drive\shellex\ContextMenuHandlers\AwayZip",
    ];

    fn notify() {
        use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
    }

    pub fn dll_path() -> Result<std::path::PathBuf, String> {
        Ok(exe_path()?.with_file_name("AwayZipShell.dll"))
    }

    pub fn install() -> Result<String, String> {
        let dll = dll_path()?;
        if !dll.exists() {
            return Err(trf!("找不到 {}，請把它和 AwayZip.exe 放在同一個資料夾。", "{} not found. Put it in the same folder as AwayZip.exe.", dll.display()));
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (clsid, _) = hkcu
            .create_subkey(format!(r"Software\Classes\CLSID\{CLSID}"))
            .map_err(|e| e.to_string())?;
        clsid.set_value("", &"AwayZip 右鍵選單").map_err(|e| e.to_string())?;
        let (inproc, _) = clsid.create_subkey("InprocServer32").map_err(|e| e.to_string())?;
        inproc.set_value("", &dll.to_string_lossy().to_string()).map_err(|e| e.to_string())?;
        inproc.set_value("ThreadingModel", &"Apartment").map_err(|e| e.to_string())?;
        for k in HANDLER_KEYS {
            let (key, _) = hkcu.create_subkey(k).map_err(|e| e.to_string())?;
            key.set_value("", &CLSID).map_err(|e| e.to_string())?;
        }
        notify();
        Ok(tr("已加入檔案總管右鍵選單。\nWindows 11 請在右鍵選單點「顯示其他選項」（或按 Shift+F10）。", "Added to the Explorer context menu.\nOn Windows 11, choose \"Show more options\" (or press Shift+F10).").into())
    }

    pub fn uninstall() -> Result<String, String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for k in HANDLER_KEYS {
            let _ = hkcu.delete_subkey_all(k);
        }
        let _ = hkcu.delete_subkey_all(format!(r"Software\Classes\CLSID\{CLSID}"));
        notify();
        Ok(tr("已從檔案總管右鍵選單移除。\n若 DLL 仍被檔案總管佔用，重新登入後即可刪除。", "Removed from the Explorer context menu.\nIf Explorer still holds the DLL, sign out and back in before deleting it.").into())
    }

    pub fn is_installed() -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        hkcu.open_subkey(HANDLER_KEYS[0]).is_ok()
    }
}

// ---------------------------------------------------------------------------
// Linux
// ---------------------------------------------------------------------------

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn data_dir() -> Result<PathBuf, String> {
        dirs::data_dir().ok_or_else(|| tr("找不到使用者資料夾", "User data folder not found").to_string())
    }

    fn write_exec(path: &PathBuf, content: &str) -> Result<(), String> {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(path, content).map_err(|e| e.to_string())?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
    }

    fn files() -> Result<Vec<(PathBuf, String)>, String> {
        files_for(crate::i18n::en())
    }

    fn files_for(en: bool) -> Result<Vec<(PathBuf, String)>, String> {
        let [l0, l1, l2, l3] = labels(en);
        let exe = exe_path()?.to_string_lossy().to_string();
        let d = data_dir()?;
        let q = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
        let ex = q(&exe);
        let mut v = Vec::new();
        // Nautilus（GNOME 檔案）：右鍵 → 指令稿
        let ns = d.join("nautilus/scripts");
        for (name, arg) in [(l0, "--compress"), (l1, "--compress-zip"), (l2, "--extract"), (l3, "--extract-here")] {
            v.push((ns.join(name), format!("#!/bin/sh\nexec {ex} {arg} \"$@\"\n")));
        }
        // Nemo（Cinnamon）
        let na = d.join("nemo/actions");
        let exts = ARCHIVE_EXTS.join(";");
        v.push((
            na.join("awayzip-compress.nemo_action"),
            format!("[Nemo Action]\nName={l0}\nExec={exe} --compress %F\nSelection=notnone\nExtensions=any;\n"),
        ));
        v.push((
            na.join("awayzip-compress-zip.nemo_action"),
            format!("[Nemo Action]\nName={}\nExec={exe} --compress-zip %F\nSelection=notnone\nExtensions=any;\n", if en { "Compress to \"%N.zip\" with AwayZip" } else { "用AwayZip壓縮成 \"%N.zip\"" }),
        ));
        v.push((
            na.join("awayzip-extract.nemo_action"),
            format!("[Nemo Action]\nName={l2}\nExec={exe} --extract %F\nSelection=notnone\nExtensions={exts};\n"),
        ));
        v.push((
            na.join("awayzip-extract-here.nemo_action"),
            format!("[Nemo Action]\nName={l3}\nExec={exe} --extract-here %F\nSelection=notnone\nExtensions={exts};\n"),
        ));
        // Dolphin（KDE）
        let km = d.join("kio/servicemenus");
        v.push((
            km.join("awayzip-compress.desktop"),
            format!(
                "[Desktop Entry]\nType=Service\nMimeType=all/all;\nActions=compress;compresszip;\nX-KDE-Priority=TopLevel\n\n\
                 [Desktop Action compress]\nName={l0}\nIcon=package-x-generic\nExec={ex} --compress %F\n\n\
                 [Desktop Action compresszip]\nName={l1}\nIcon=package-x-generic\nExec={ex} --compress-zip %F\n"
            ),
        ));
        v.push((
            km.join("awayzip-extract.desktop"),
            format!(
                "[Desktop Entry]\nType=Service\nMimeType=application/zip;application/x-7z-compressed;application/vnd.rar;application/x-rar;\
                 application/x-tar;application/x-compressed-tar;application/x-bzip-compressed-tar;application/x-xz-compressed-tar;\
                 application/x-zstd-compressed-tar;application/gzip;application/x-bzip2;application/x-xz;application/zstd;\
                 application/x-cd-image;application/x-iso9660-image;\nActions=extract;extracthere;\nX-KDE-Priority=TopLevel\n\n\
                 [Desktop Action extract]\nName={l2}\nIcon=archive-extract\nExec={ex} --extract %F\n\n\
                 [Desktop Action extracthere]\nName={l3}\nIcon=archive-extract\nExec={ex} --extract-here %F\n"
            ),
        ));
        Ok(v)
    }

    pub fn install() -> Result<String, String> {
        let _ = uninstall();
        for (p, c) in files()? {
            write_exec(&p, &c)?;
        }
        Ok(tr("已加入 Nautilus（指令稿子選單）、Nemo、Dolphin 的右鍵選單。\n可能需要重新開啟檔案管理員。", "Added to the Nautilus (Scripts submenu), Nemo and Dolphin context menus.\nYou may need to restart the file manager.").into())
    }

    pub fn uninstall() -> Result<String, String> {
        for en in [false, true] {
            for (p, _) in files_for(en)? {
                let _ = fs::remove_file(p);
            }
        }
        Ok(tr("已移除右鍵選單。", "Removed from the context menu.").into())
    }

    pub fn is_installed() -> bool {
        [false, true].iter().any(|&en| files_for(en).map(|f| f.iter().any(|(p, _)| p.exists())).unwrap_or(false))
    }
}

// ---------------------------------------------------------------------------
// macOS
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn items(en: bool) -> [(&'static str, &'static str, bool); 4] {
        let [l0, l1, l2, l3] = labels(en);
        [(l0, "--compress", false), (l1, "--compress-zip", false), (l2, "--extract", true), (l3, "--extract-here", true)]
    }

    fn services_dir() -> Result<PathBuf, String> {
        Ok(dirs::home_dir().ok_or(tr("找不到家目錄", "Home folder not found"))?.join("Library/Services"))
    }

    fn xml_escape(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }

    fn info_plist(name: &str, archives_only: bool) -> String {
        let types = if archives_only {
            ARCHIVE_EXTS.iter().map(|e| format!("<string>{e}</string>")).collect::<Vec<_>>().join("")
        } else {
            String::new()
        };
        let file_types = if archives_only {
            format!("<key>NSSendFileTypes</key><array><string>public.archive</string><string>public.data</string></array><key>NSRequiredFileExtensions</key><array>{types}</array>")
        } else {
            "<key>NSSendFileTypes</key><array><string>public.item</string></array>".to_string()
        };
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>NSServices</key><array><dict>
<key>NSMenuItem</key><dict><key>default</key><string>{}</string></dict>
<key>NSMessage</key><string>runWorkflowAsService</string>
<key>NSRequiredContext</key><dict><key>NSApplicationIdentifier</key><string>com.apple.finder</string></dict>
{file_types}
</dict></array>
</dict></plist>
"#,
            xml_escape(name)
        )
    }

    fn document_wflow(command: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>AMApplicationBuild</key><string>523</string>
<key>AMApplicationVersion</key><string>2.10</string>
<key>AMDocumentVersion</key><string>2</string>
<key>actions</key><array><dict><key>action</key><dict>
<key>AMAccepts</key><dict><key>Container</key><string>List</string><key>Optional</key><true/><key>Types</key><array><string>com.apple.cocoa.path</string></array></dict>
<key>AMActionVersion</key><string>2.0.3</string>
<key>AMApplication</key><array><string>Automator</string></array>
<key>AMParameterProperties</key><dict><key>COMMAND_STRING</key><dict/><key>CheckedForUserDefaultShell</key><dict/><key>inputMethod</key><dict/><key>shell</key><dict/><key>source</key><dict/></dict>
<key>AMProvides</key><dict><key>Container</key><string>List</string><key>Types</key><array><string>com.apple.cocoa.string</string></array></dict>
<key>ActionBundlePath</key><string>/System/Library/Automator/Run Shell Script.action</string>
<key>ActionName</key><string>Run Shell Script</string>
<key>ActionParameters</key><dict>
<key>COMMAND_STRING</key><string>{}</string>
<key>CheckedForUserDefaultShell</key><true/>
<key>inputMethod</key><integer>1</integer>
<key>shell</key><string>/bin/bash</string>
<key>source</key><string></string>
</dict>
<key>BundleIdentifier</key><string>com.apple.RunShellScript</string>
<key>CFBundleVersion</key><string>2.0.3</string>
<key>CanShowSelectedItemsWhenRun</key><false/>
<key>CanShowWhenRun</key><true/>
<key>Category</key><array><string>AMCategoryUtilities</string></array>
<key>Class Name</key><string>RunShellScriptAction</string>
<key>InputUUID</key><string>A1B2C3D4-0000-4000-8000-000000000001</string>
<key>Keywords</key><array><string>Shell</string></array>
<key>OutputUUID</key><string>A1B2C3D4-0000-4000-8000-000000000002</string>
<key>UUID</key><string>A1B2C3D4-0000-4000-8000-000000000003</string>
<key>UnlocalizedApplications</key><array><string>Automator</string></array>
<key>arguments</key><dict/>
<key>isViewVisible</key><integer>1</integer>
<key>location</key><string>309.000000:253.000000</string>
</dict><key>isViewVisible</key><integer>1</integer></dict></array>
<key>connectors</key><dict/>
<key>workflowMetaData</key><dict>
<key>applicationBundleIDsByPath</key><dict/>
<key>applicationPaths</key><array/>
<key>inputTypeIdentifier</key><string>com.apple.Automator.fileSystemObject</string>
<key>outputTypeIdentifier</key><string>com.apple.Automator.nothing</string>
<key>presentationMode</key><integer>15</integer>
<key>processesInput</key><false/>
<key>serviceApplicationBundleID</key><string>com.apple.finder</string>
<key>serviceApplicationPath</key><string>/System/Library/CoreServices/Finder.app</string>
<key>serviceInputTypeIdentifier</key><string>com.apple.Automator.fileSystemObject</string>
<key>serviceOutputTypeIdentifier</key><string>com.apple.Automator.nothing</string>
<key>serviceProcessesInput</key><false/>
<key>systemImageName</key><string>NSActionTemplate</string>
<key>useAutomaticInputType</key><false/>
<key>workflowTypeIdentifier</key><string>com.apple.Automator.servicesMenu</string>
</dict>
</dict></plist>
"#,
            xml_escape(command)
        )
    }

    pub fn install() -> Result<String, String> {
        let exe = exe_path()?.to_string_lossy().to_string();
        let dir = services_dir()?;
        let _ = uninstall();
        for (name, arg, archives_only) in items(crate::i18n::en()) {
            let base = dir.join(format!("{name}.workflow")).join("Contents");
            fs::create_dir_all(&base).map_err(|e| e.to_string())?;
            fs::write(base.join("Info.plist"), info_plist(name, archives_only)).map_err(|e| e.to_string())?;
            let cmd = format!("'{}' {arg} \"$@\" >/dev/null 2>&1 &", exe.replace('\'', r"'\''"));
            fs::write(base.join("document.wflow"), document_wflow(&cmd)).map_err(|e| e.to_string())?;
        }
        let _ = std::process::Command::new("/System/Library/CoreServices/pbs").arg("-update").status();
        Ok(tr("已加入 Finder 右鍵選單的「快速動作」。\n若沒有出現，請到「系統設定 → 鍵盤 → 鍵盤快速鍵 → 服務」勾選。", "Added Quick Actions to the Finder context menu.\nIf they don't appear, enable them in System Settings → Keyboard → Keyboard Shortcuts → Services.").into())
    }

    pub fn uninstall() -> Result<String, String> {
        let dir = services_dir()?;
        for (name, _, _) in items(false).into_iter().chain(items(true)) {
            let _ = fs::remove_dir_all(dir.join(format!("{name}.workflow")));
        }
        let _ = std::process::Command::new("/System/Library/CoreServices/pbs").arg("-update").status();
        Ok(tr("已移除 Finder 快速動作。", "Removed the Finder Quick Actions.").into())
    }

    pub fn is_installed() -> bool {
        services_dir().map(|d| [false, true].iter().any(|&en| d.join(format!("{}.workflow", items(en)[0].0)).exists())).unwrap_or(false)
    }
}

pub use imp::{install, is_installed, uninstall};
