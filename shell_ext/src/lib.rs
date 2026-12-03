//! AwayZip 的 Windows 檔案總管右鍵選單（IContextMenu 殼層擴充 DLL）。
//!
//! 選取檔案或資料夾時加入：
//!   用AwayZip壓縮
//!   用AwayZip壓縮成 "名稱.zip"
//! 選取的全是壓縮檔時再加入：
//!   用AwayZip解壓縮
//!   用AwayZip解壓縮到這
//!
//! 點選後啟動同一個資料夾裡的 AwayZip.exe，選取多個檔案時用暫存清單檔傳遞路徑。
#![cfg(windows)]
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::ffi::c_void;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    HBITMAP, HGDIOBJ, SelectObject,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
use windows::Win32::System::Registry::HKEY;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// 必須與 src/shell_integration.rs 的 CLSID 相同。
pub const CLSID_AWAYZIP: GUID = GUID::from_u128(0x6B1D2F4A_8C3E_4E5B_9A7D_2F1C0B9E8A31);

const ARCHIVE_EXTS: &[&str] = &[
    ".zip", ".7z", ".7z.001", ".rar", ".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tbz", ".tar.xz", ".txz",
    ".tar.zst", ".tzst", ".gz", ".bz2", ".xz", ".zst", ".iso", ".jar", ".apk",
];

#[derive(Clone, Copy)]
enum Cmd {
    Compress,
    CompressZip,
    Extract,
    ExtractHere,
}

impl Cmd {
    fn arg(self) -> &'static str {
        match self {
            Cmd::Compress => "--compress",
            Cmd::CompressZip => "--compress-zip",
            Cmd::Extract => "--extract",
            Cmd::ExtractHere => "--extract-here",
        }
    }
}

fn is_archive(path: &str) -> bool {
    let l = path.to_lowercase();
    ARCHIVE_EXTS.iter().any(|e| l.ends_with(e)) && std::path::Path::new(path).is_file()
}

fn file_name(p: &str) -> String {
    std::path::Path::new(p.trim_end_matches(['\\', '/']))
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn stem(name: &str) -> String {
    let l = name.to_lowercase();
    for e in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst"] {
        if l.ends_with(e) && name.len() > e.len() {
            return name[..name.len() - e.len()].to_string();
        }
    }
    match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => name.to_string(),
    }
}

/// 與 awayzip 的 default_archive_name 相同規則。
pub fn archive_name(files: &[String]) -> String {
    let name = match files {
        [one] => {
            let n = file_name(one);
            // 本身就是壓縮檔時保留完整檔名（aaa.csv.zip → aaa.csv.zip.zip），否則會和原檔同名
            if std::path::Path::new(one).is_dir() || is_archive(one) { n } else { stem(&n) }
        }
        [first, ..] => std::path::Path::new(first)
            .parent()
            .map(|p| file_name(&p.to_string_lossy()))
            .unwrap_or_default(),
        [] => String::new(),
    };
    if name.is_empty() || name.ends_with(':') { (if english() { "Archive" } else { "壓縮檔" }).into() } else { name }
}

/// Windows 命令列參數的引號處理（結尾的反斜線要加倍）。
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in s.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
                continue;
            }
            _ => {}
        }
        if c != '\\' {
            out.push_str(&"\\".repeat(backslashes));
            backslashes = 0;
            out.push(c);
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

fn exe_path() -> Option<std::path::PathBuf> {
    unsafe {
        let mut hmod = HMODULE::default();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(exe_path as *const u16),
            &mut hmod,
        )
        .ok()?;
        let mut buf = vec![0u16; 32768];
        let n = GetModuleFileNameW(Some(hmod), &mut buf) as usize;
        if n == 0 {
            return None;
        }
        let dll = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]));
        Some(dll.with_file_name("AwayZip.exe"))
    }
}

fn launch(cmd: Cmd, files: &[String]) -> Result<()> {
    let exe = exe_path().ok_or_else(|| Error::from(E_FAIL))?;
    let params = if files.len() == 1 {
        format!("{} {}", cmd.arg(), quote(&files[0]))
    } else {
        let dir = std::env::temp_dir().join("AwayZip");
        let _ = std::fs::create_dir_all(&dir);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let list = dir.join(format!("list-{stamp}.txt"));
        std::fs::write(&list, files.join("\n")).map_err(|_| Error::from(E_FAIL))?;
        format!("{} --list-file {}", cmd.arg(), quote(&list.to_string_lossy()))
    };
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(exe.as_os_str()),
            &HSTRING::from(params),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if r.0 as usize > 32 { Ok(()) } else { Err(E_FAIL.into()) }
}

/// 介面語言：讀取 AwayZip 的設定檔（%APPDATA%\AwayZip\config.json），沒設定時依系統語言。
pub fn english() -> bool {
    let cfg = std::env::var_os("APPDATA")
        .map(|d| std::path::PathBuf::from(d).join("AwayZip").join("config.json"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.split_whitespace().collect::<String>());
    match cfg {
        Some(s) if s.contains("\"language\":\"en\"") => true,
        Some(s) if s.contains("\"language\":\"zh\"") => false,
        _ => {
            let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
            id & 0x3ff != 0x04
        }
    }
}

/// 依選取內容產生選單項目。
pub fn menu_items(files: &[String]) -> Vec<(u8, String)> {
    let en = english();
    let name = archive_name(files);
    let mut v = if en {
        vec![(0, "Compress with AwayZip...".to_string()), (1, format!("Compress to \"{name}.zip\" with AwayZip"))]
    } else {
        vec![(0, "用AwayZip壓縮".to_string()), (1, format!("用AwayZip壓縮成 \"{name}.zip\""))]
    };
    if !files.is_empty() && files.iter().all(|f| is_archive(f)) {
        if en {
            v.push((2, "Extract with AwayZip...".into()));
            v.push((3, "Extract here with AwayZip".into()));
        } else {
            v.push((2, "用AwayZip解壓縮".into()));
            v.push((3, "用AwayZip解壓縮到這".into()));
        }
    }
    v
}

fn cmd_of(code: u8) -> Cmd {
    match code {
        0 => Cmd::Compress,
        1 => Cmd::CompressZip,
        2 => Cmd::Extract,
        _ => Cmd::ExtractHere,
    }
}

/// 選單項目前面的圖示：從 AwayZip.exe 取出小圖示（依目前 DPI 的大小），畫成 32 位元含透明度的點陣圖。
fn menu_bitmap() -> Option<HBITMAP> {
    let exe = exe_path()?;
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16);
        let mut hicon = HICON::default();
        SHDefExtractIconW(&HSTRING::from(exe.as_os_str()), 0, 0, Some(&mut hicon), None, size as u32).ok().ok()?;
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // 由上往下
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        if let Some(bmp) = bmp {
            let old = SelectObject(dc, HGDIOBJ(bmp.0));
            // 底色全透明；DrawIconEx 會畫出預乘透明度的像素，選單可以直接使用
            let _ = DrawIconEx(dc, 0, 0, hicon, size, size, 0, None, DI_NORMAL);
            SelectObject(dc, old);
        }
        let _ = DeleteDC(dc);
        let _ = DestroyIcon(hicon);
        bmp
    }
}

#[implement(IShellExtInit, IContextMenu)]
struct ContextMenu {
    files: RefCell<Vec<String>>,
    cmds: RefCell<Vec<u8>>,
    /// 選單圖示，選單關閉、物件釋放時刪除
    bitmap: RefCell<Option<HBITMAP>>,
}

impl Drop for ContextMenu {
    fn drop(&mut self) {
        if let Some(b) = self.bitmap.get_mut().take() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(b.0));
            }
        }
    }
}

impl IShellExtInit_Impl for ContextMenu_Impl {
    fn Initialize(&self, _pidlfolder: *const ITEMIDLIST, pdtobj: Ref<IDataObject>, _hkeyprogid: HKEY) -> Result<()> {
        let obj = pdtobj.ok()?;
        let fmt = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let mut medium = unsafe { obj.GetData(&fmt)? };
        let hdrop = HDROP(unsafe { medium.u.hGlobal.0 });
        let n = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
        let mut files = Vec::with_capacity(n as usize);
        for i in 0..n {
            let len = unsafe { DragQueryFileW(hdrop, i, None) } as usize;
            let mut buf = vec![0u16; len + 1];
            unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) };
            files.push(String::from_utf16_lossy(&buf[..len]));
        }
        unsafe { ReleaseStgMedium(&mut medium) };
        *self.files.borrow_mut() = files;
        Ok(())
    }
}

impl IContextMenu_Impl for ContextMenu_Impl {
    fn QueryContextMenu(&self, hmenu: HMENU, indexmenu: u32, idcmdfirst: u32, idcmdlast: u32, uflags: u32) -> HRESULT {
        if uflags & CMF_DEFAULTONLY != 0 {
            return HRESULT(0);
        }
        let files = self.files.borrow();
        if files.is_empty() {
            return HRESULT(0);
        }
        let items = menu_items(&files);
        if self.bitmap.borrow().is_none() {
            *self.bitmap.borrow_mut() = menu_bitmap();
        }
        let bitmap = *self.bitmap.borrow();
        let mut pos = indexmenu;
        let mut cmds = Vec::new();
        unsafe {
            let _ = InsertMenuW(hmenu, pos, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            pos += 1;
            for (i, (code, label)) in items.iter().enumerate() {
                let id = idcmdfirst + i as u32;
                if id > idcmdlast {
                    break;
                }
                let text = HSTRING::from(label.as_str());
                if InsertMenuW(hmenu, pos, MF_BYPOSITION | MF_STRING, id as usize, &text).is_ok() {
                    if let Some(b) = bitmap {
                        let info = MENUITEMINFOW {
                            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                            fMask: MIIM_BITMAP,
                            hbmpItem: b,
                            ..Default::default()
                        };
                        let _ = SetMenuItemInfoW(hmenu, pos, true, &info);
                    }
                    pos += 1;
                }
                cmds.push(*code);
            }
            let _ = InsertMenuW(hmenu, pos, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
        }
        let count = cmds.len() as i32;
        *self.cmds.borrow_mut() = cmds;
        HRESULT(count)
    }

    fn InvokeCommand(&self, pici: *const CMINVOKECOMMANDINFO) -> Result<()> {
        if pici.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let verb = unsafe { (*pici).lpVerb.0 } as usize;
        if verb >> 16 != 0 {
            // 以字串指定的動詞，我們沒有提供
            return Err(E_INVALIDARG.into());
        }
        let code = *self.cmds.borrow().get(verb).ok_or_else(|| Error::from(E_INVALIDARG))?;
        let files = self.files.borrow().clone();
        launch(cmd_of(code), &files)
    }

    fn GetCommandString(&self, _idcmd: usize, _utype: u32, _reserved: *const u32, _pszname: PSTR, _cchmax: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, punkouter: Ref<IUnknown>, riid: *const GUID, ppvobject: *mut *mut c_void) -> Result<()> {
        if ppvobject.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppvobject = std::ptr::null_mut() };
        if punkouter.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unk: IUnknown = ContextMenu { files: RefCell::new(vec![]), cmds: RefCell::new(vec![]), bitmap: RefCell::new(None) }.into();
        unsafe { unk.query(riid, ppvobject).ok() }
    }

    fn LockServer(&self, _flock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// COM 進入點。
///
/// # Safety
/// 由 COM 呼叫，指標必須有效。
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(rclsid: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if ppv.is_null() || rclsid.is_null() {
        return E_POINTER;
    }
    unsafe {
        *ppv = std::ptr::null_mut();
        if *rclsid != CLSID_AWAYZIP {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let f: IClassFactory = Factory.into();
        f.query(riid, ppv)
    }
}

/// 檔案總管會長期載入這個 DLL；回傳 S_FALSE 表示不要卸載。
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
