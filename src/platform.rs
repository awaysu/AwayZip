//! 平台相關功能：磁碟清單、系統字碼頁、檔案類型名稱。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// 非 UTF-8 檔名要用的舊式編碼（Windows 依系統字碼頁，例如繁中 = Big5）。
pub fn system_legacy_encoding() -> Option<&'static encoding_rs::Encoding> {
    static ENC: OnceLock<Option<&'static encoding_rs::Encoding>> = OnceLock::new();
    *ENC.get_or_init(|| {
        #[cfg(windows)]
        {
            let acp = unsafe { windows_sys::Win32::Globalization::GetACP() };
            Some(match acp {
                950 => encoding_rs::BIG5,
                936 => encoding_rs::GBK,
                932 => encoding_rs::SHIFT_JIS,
                949 => encoding_rs::EUC_KR,
                1250 => encoding_rs::WINDOWS_1250,
                1251 => encoding_rs::WINDOWS_1251,
                1252 => encoding_rs::WINDOWS_1252,
                874 => encoding_rs::WINDOWS_874,
                _ => return None,
            })
        }
        #[cfg(not(windows))]
        {
            None
        }
    })
}

/// 可選的磁碟或根目錄。
pub fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| PathBuf::from(format!("{}:\\", (b'A' + i) as char)))
            .collect()
    }
    #[cfg(not(windows))]
    {
        let mut v = vec![PathBuf::from("/")];
        if let Some(h) = dirs::home_dir() {
            v.push(h);
        }
        let mut extra_roots = vec![PathBuf::from("/Volumes"), PathBuf::from("/mnt")];
        if let Ok(user) = std::env::var("USER") {
            extra_roots.push(PathBuf::from(format!("/media/{user}")));
            extra_roots.push(PathBuf::from(format!("/run/media/{user}")));
        }
        for root in extra_roots {
            if let Ok(rd) = std::fs::read_dir(&root) {
                for e in rd.flatten() {
                    if e.path().is_dir() {
                        v.push(e.path());
                    }
                }
            }
        }
        v
    }
}

/// 檔案類型名稱（Windows 用系統的類型描述，例如「文字文件」）。
pub fn type_name(name: &str, is_dir: bool) -> String {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    if is_dir {
        return "資料夾".into();
    }
    let ext = match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => return "檔案".into(),
    };
    let cache = CACHE.get_or_init(Default::default);
    if let Some(s) = cache.lock().ok().and_then(|c| c.get(&ext).cloned()) {
        return s;
    }
    let s = query_type_name(&ext).unwrap_or_else(|| format!("{} 檔案", ext.to_uppercase()));
    if let Ok(mut c) = cache.lock() {
        c.insert(ext, s.clone());
    }
    s
}

#[cfg(windows)]
fn query_type_name(ext: &str) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW};
    let wide: Vec<u16> = format!("x.{ext}").encode_utf16().chain(Some(0)).collect();
    let mut info: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let r = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            FILE_ATTRIBUTE_NORMAL,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        )
    };
    if r == 0 {
        return None;
    }
    let len = info.szTypeName.iter().position(|&c| c == 0).unwrap_or(info.szTypeName.len());
    let s = String::from_utf16_lossy(&info.szTypeName[..len]);
    (!s.is_empty()).then_some(s)
}

#[cfg(not(windows))]
fn query_type_name(_ext: &str) -> Option<String> {
    None
}

/// 檔案大小顯示（KB 為主，和檔案總管一致）。
pub fn format_size(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if v >= 100.0 { format!("{v:.0} {}", UNITS[u]) } else { format!("{v:.1} {}", UNITS[u]) }
}

pub fn format_time(t: Option<chrono::NaiveDateTime>) -> String {
    t.map(|t| t.format("%Y/%m/%d %H:%M").to_string()).unwrap_or_default()
}
