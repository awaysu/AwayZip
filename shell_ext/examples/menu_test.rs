//! 不經過檔案總管，直接測試右鍵選單 DLL。
//! 用法：cargo run -p awayzip_shell --example menu_test -- <dll> [--invoke N] <檔案…>
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use std::ffi::c_void;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::*;

    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let dll = args.remove(0);
    let mut invoke: Option<usize> = None;
    if args.first().map(String::as_str) == Some("--invoke") {
        invoke = args.get(1).and_then(|s| s.parse().ok());
        args.drain(0..2);
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let lib = LoadLibraryW(&HSTRING::from(dll))?;
        let get: unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(GetProcAddress(lib, s!("DllGetClassObject")).expect("DllGetClassObject"));
        let mut factory: Option<IClassFactory> = None;
        get(&AwayZipShell::CLSID_AWAYZIP, &IClassFactory::IID, &mut factory as *mut _ as *mut *mut c_void).ok()?;
        let factory = factory.unwrap();
        let init: IShellExtInit = factory.CreateInstance(None)?;

        // 由路徑建立 IDataObject（和檔案總管傳進來的一樣）
        let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
        for a in &args {
            let mut p = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(a.as_str()), None, &mut p, 0, None)?;
            pidls.push(p);
        }
        let ptrs: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
        let arr = SHCreateShellItemArrayFromIDLists(&ptrs)?;
        let data: IDataObject = arr.BindToHandler(None, &BHID_DataObject)?;
        init.Initialize(None, &data, None)?;

        let menu: IContextMenu = init.cast()?;
        let hmenu = CreatePopupMenu()?;
        let hr = menu.QueryContextMenu(hmenu, 0, 100, 0x7FFF, CMF_NORMAL);
        println!("QueryContextMenu 回傳 {} 個指令", hr.0);
        for i in 0..GetMenuItemCount(Some(hmenu)) {
            let mut buf = [0u16; 260];
            let n = GetMenuStringW(hmenu, i as u32, Some(&mut buf), MF_BYPOSITION);
            let id = GetMenuItemID(hmenu, i);
            if n == 0 {
                println!("  ──────");
            } else {
                let mut info = MENUITEMINFOW { cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_BITMAP, ..Default::default() };
                let _ = GetMenuItemInfoW(hmenu, i as u32, true, &mut info);
                let mut bm = windows::Win32::Graphics::Gdi::BITMAP::default();
                let icon = if info.hbmpItem.is_invalid() {
                    "無圖示".to_string()
                } else {
                    windows::Win32::Graphics::Gdi::GetObjectW(
                        windows::Win32::Graphics::Gdi::HGDIOBJ(info.hbmpItem.0),
                        std::mem::size_of_val(&bm) as i32,
                        Some(&mut bm as *mut _ as *mut c_void),
                    );
                    // 存成原始 BGRA 讓測試腳本檢查
                    if let Ok(path) = std::env::var("MENU_ICON_DUMP") {
                        let len = (bm.bmWidthBytes * bm.bmHeight) as usize;
                        let px = std::slice::from_raw_parts(bm.bmBits as *const u8, len);
                        let _ = std::fs::write(&path, px);
                    }
                    format!("圖示 {}x{} {}bpp", bm.bmWidth, bm.bmHeight, bm.bmBitsPixel)
                };
                println!("  [{}] {}  ({icon})", id as i32 - 100, String::from_utf16_lossy(&buf[..n as usize]));
            }
        }
        if let Some(n) = invoke {
            let info = CMINVOKECOMMANDINFO {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32,
                lpVerb: PCSTR(n as *const u8),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            menu.InvokeCommand(&info)?;
            println!("已執行指令 {n}");
        }
        for p in pidls {
            CoTaskMemFree(Some(p as *const c_void));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
