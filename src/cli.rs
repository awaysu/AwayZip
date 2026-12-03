//! 命令列參數。右鍵選單會用這些參數啟動 AwayZip。
//!
//! ```text
//! awayzip [路徑]                      開啟主視窗
//! awayzip --compress <檔案…>          顯示「壓縮成檔案」對話框
//! awayzip --compress-zip <檔案…>      直接壓縮成 <名稱>.zip
//! awayzip --extract <壓縮檔…>         顯示「解壓縮到」對話框
//! awayzip --extract-here <壓縮檔…>    解壓縮到壓縮檔所在的資料夾
//! awayzip --list-file <檔案>          從檔案讀取路徑（每行一個，讀完即刪除）
//! awayzip --register | --unregister   安裝/移除右鍵選單
//! awayzip --register-types | --unregister-types   壓縮檔類型關聯到 AwayZip（讓壓縮檔可以用 AwayZip 開啟）
//! awayzip --cli-list|--cli-test <壓縮檔> [密碼]
//! awayzip --cli-extract <壓縮檔> <目的地> [密碼]
//! awayzip --cli-compress <格式> <等級0-5> <輸出> <來源…> [--password 密碼] [--split 位元組]
//! ```

use std::path::PathBuf;

use crate::archive::{self, Level, OutFormat};

pub enum Launch {
    Main(Option<PathBuf>),
    Compress(Vec<PathBuf>),
    CompressZip(Vec<PathBuf>),
    Extract(Vec<PathBuf>),
    ExtractHere(Vec<PathBuf>),
    Console(i32),
}

fn attach_console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

pub fn parse(args: &[String]) -> Launch {
    let mut mode: Option<&str> = None;
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--compress" | "--compress-zip" | "--extract" | "--extract-here" => mode = Some(a),
            "--list-file" => {
                if let Some(f) = args.get(i + 1) {
                    if let Ok(s) = std::fs::read_to_string(f) {
                        paths.extend(s.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from));
                    }
                    let _ = std::fs::remove_file(f);
                    i += 1;
                }
            }
            "--register" | "--unregister" | "--register-types" | "--unregister-types" => {
                attach_console();
                let r = match a {
                    "--register" => crate::shell_integration::install(),
                    "--unregister" => crate::shell_integration::uninstall(),
                    "--register-types" => crate::shell_integration::assoc::register(),
                    _ => crate::shell_integration::assoc::unregister(),
                };
                return Launch::Console(match r {
                    Ok(m) => {
                        println!("{m}");
                        0
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        1
                    }
                });
            }
            s if s.starts_with("--cli-") => {
                attach_console();
                return Launch::Console(run_cli(s, &args[i + 1..]));
            }
            _ => paths.push(PathBuf::from(a)),
        }
        i += 1;
    }
    match mode {
        Some("--compress") if !paths.is_empty() => Launch::Compress(paths),
        Some("--compress-zip") if !paths.is_empty() => Launch::CompressZip(paths),
        Some("--extract") if !paths.is_empty() => Launch::Extract(paths),
        Some("--extract-here") if !paths.is_empty() => Launch::ExtractHere(paths),
        _ => Launch::Main(paths.into_iter().next()),
    }
}

/// 給測試與自動化用的命令列模式。
fn run_cli(cmd: &str, rest: &[String]) -> i32 {
    let progress = archive::Progress::default();
    let res: Result<String, archive::ArcError> = (|| match cmd {
        "--cli-list" => {
            let p = PathBuf::from(rest.first().ok_or(archive::ArcError::Other("缺少壓縮檔".into()))?);
            let mut entries = archive::list(&p, rest.get(1).map(String::as_str))?;
            entries.sort_by(|a, b| a.path.cmp(&b.path));
            let mut s = String::new();
            for e in entries {
                s.push_str(&format!(
                    "{}\t{}\t{}\t{}{}\n",
                    if e.is_dir { "D" } else { "F" },
                    e.size,
                    crate::platform::format_time(e.modified),
                    e.path,
                    if e.encrypted { "\t[加密]" } else { "" }
                ));
            }
            Ok(s)
        }
        "--cli-test" => {
            let p = PathBuf::from(rest.first().ok_or(archive::ArcError::Other("缺少壓縮檔".into()))?);
            let n = archive::test(&p, rest.get(1).map(String::as_str), &progress)?;
            Ok(format!("OK，{n} 個檔案沒有錯誤"))
        }
        "--cli-extract" => {
            let p = PathBuf::from(rest.first().ok_or(archive::ArcError::Other("缺少壓縮檔".into()))?);
            let d = PathBuf::from(rest.get(1).ok_or(archive::ArcError::Other("缺少目的地".into()))?);
            let sel = archive::Selection::all();
            archive::extract(
                &p,
                &archive::ExtractOptions {
                    dest: &d,
                    password: rest.get(2).map(String::as_str),
                    selection: &sel,
                    overwrite: archive::Overwrite::Overwrite,
                },
                &progress,
            )?;
            Ok("OK".into())
        }
        "--cli-delete" => {
            let p = PathBuf::from(rest.first().ok_or(archive::ArcError::Other("缺少壓縮檔".into()))?);
            archive::delete_entries(&p, &rest[1..], None, &progress)?;
            Ok("OK".into())
        }
        "--cli-compress" => {
            let fmt = rest.first().map(String::as_str).unwrap_or("zip");
            let format = OutFormat::ALL
                .into_iter()
                .find(|f| f.ext() == fmt)
                .ok_or(archive::ArcError::Other(format!("未知格式 {fmt}")))?;
            let lv: usize = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
            let out = PathBuf::from(rest.get(2).ok_or(archive::ArcError::Other("缺少輸出檔".into()))?);
            let mut sources = Vec::new();
            let mut password = None;
            let mut split = None;
            let mut j = 3;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--password" => {
                        password = rest.get(j + 1).cloned();
                        j += 1;
                    }
                    "--split" => {
                        split = rest.get(j + 1).and_then(|s| s.parse().ok());
                        j += 1;
                    }
                    s => sources.push(PathBuf::from(s)),
                }
                j += 1;
            }
            let opts = archive::CompressOptions {
                format,
                level: Level::ALL[lv.min(5)],
                password,
                split_size: split,
            };
            archive::compress(&sources, &out, &opts, &progress)?;
            Ok("OK".into())
        }
        _ => Err(archive::ArcError::Other(format!("未知指令 {cmd}"))),
    })();
    match res {
        Ok(s) => {
            println!("{s}");
            0
        }
        Err(e) => {
            eprintln!("錯誤：{e}");
            1
        }
    }
}
