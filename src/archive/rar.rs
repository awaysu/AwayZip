//! RAR：只支援列出與解壓縮（使用 RARLAB 的 unRAR 原始碼，依其授權不得用來建立 RAR）。

use crate::i18n::tr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use unrar::error::{Code, UnrarError};

use super::*;

fn map_err(e: UnrarError, has_password: bool) -> ArcError {
    match e.code {
        Code::MissingPassword => ArcError::Password { wrong: false },
        Code::BadPassword => ArcError::Password { wrong: true },
        Code::BadData if has_password => ArcError::Password { wrong: true },
        Code::EOpen => ArcError::Other(tr("無法開啟 RAR（可能缺少分割檔）", "Cannot open RAR (a volume may be missing)").into()),
        _ => ArcError::Other(trf!("RAR 錯誤：{e}", "RAR error: {e}")),
    }
}

fn dos_time(t: u32) -> Option<chrono::NaiveDateTime> {
    let d = t >> 16;
    let tm = t & 0xFFFF;
    chrono::NaiveDate::from_ymd_opt(((d >> 9) + 1980) as i32, (d >> 5) & 15, d & 31)?
        .and_hms_opt(tm >> 11, (tm >> 5) & 63, (tm & 31) * 2)
}

fn name_of(p: &Path) -> String {
    normalize_name(&p.to_string_lossy())
}

/// 多卷 RAR 一律從第一卷開始。
fn first_part(path: &Path) -> PathBuf {
    let a = unrar::Archive::new(path);
    if a.is_multipart() { a.first_part() } else { path.to_path_buf() }
}

pub fn list(path: &Path, password: Option<&str>) -> ArcResult<Vec<Entry>> {
    let path = first_part(path);
    let pw = password.unwrap_or("").as_bytes().to_vec();
    let has_pw = !pw.is_empty();
    let ar = if has_pw { unrar::Archive::with_password(&path, &pw) } else { unrar::Archive::new(&path) };
    let open = ar.open_for_listing().map_err(|e| map_err(e, has_pw))?;
    let mut out = Vec::new();
    for h in open {
        let h = h.map_err(|e| map_err(e, has_pw))?;
        let name = name_of(&h.filename);
        if name.is_empty() {
            continue;
        }
        out.push(Entry {
            path: name,
            is_dir: h.is_directory(),
            size: h.unpacked_size,
            modified: dos_time(h.file_time),
            encrypted: h.is_encrypted(),
        });
    }
    Ok(out)
}

pub fn extract(path: &Path, opts: &ExtractOptions, progress: &Progress) -> ArcResult<()> {
    let entries = list(path, opts.password)?;
    if entries.iter().any(|e| e.encrypted) && opts.password.is_none_or(str::is_empty) {
        return Err(ArcError::Password { wrong: false });
    }
    let total: u64 = entries
        .iter()
        .filter(|e| !e.is_dir && opts.selection.matches(&e.path))
        .map(|e| e.size)
        .sum();
    progress.total.store(total, Ordering::Relaxed);

    let path = first_part(path);
    let pw = opts.password.unwrap_or("").as_bytes().to_vec();
    let has_pw = !pw.is_empty();
    let ar = if has_pw { unrar::Archive::with_password(&path, &pw) } else { unrar::Archive::new(&path) };
    let mut cur = ar.open_for_processing().map_err(|e| map_err(e, has_pw))?;
    loop {
        progress.check()?;
        let Some(h) = cur.read_header().map_err(|e| map_err(e, has_pw))? else { break };
        let entry = h.entry();
        let name = name_of(&entry.filename);
        let is_dir = entry.is_directory();
        let size = entry.unpacked_size;
        let mtime = dos_time(entry.file_time);
        let target = opts.selection.target(opts.dest, &name);
        cur = match target {
            Some(t) if is_dir => {
                fs::create_dir_all(&t)?;
                h.skip().map_err(|e| map_err(e, has_pw))?
            }
            Some(t) => {
                progress.set_current(t.display().to_string());
                if let Some(t) = prepare_file(&t, opts.overwrite, progress)? {
                    let next = h.extract_to(&t).map_err(|e| map_err(e, has_pw))?;
                    set_mtime(&t, mtime);
                    next
                } else {
                    h.skip().map_err(|e| map_err(e, has_pw))?
                }
            }
            None => h.skip().map_err(|e| map_err(e, has_pw))?,
        };
        if !is_dir && target_selected(&opts.selection, &name) {
            progress.add(size);
        }
    }
    Ok(())
}

fn target_selected(sel: &Selection, name: &str) -> bool {
    sel.matches(name)
}

pub fn test(path: &Path, password: Option<&str>, progress: &Progress) -> ArcResult<usize> {
    let entries = list(path, password)?;
    if entries.iter().any(|e| e.encrypted) && password.is_none_or(str::is_empty) {
        return Err(ArcError::Password { wrong: false });
    }
    progress.total.store(entries.iter().map(|e| e.size).sum(), Ordering::Relaxed);
    let path = first_part(path);
    let pw = password.unwrap_or("").as_bytes().to_vec();
    let has_pw = !pw.is_empty();
    let ar = if has_pw { unrar::Archive::with_password(&path, &pw) } else { unrar::Archive::new(&path) };
    let mut cur = ar.open_for_processing().map_err(|e| map_err(e, has_pw))?;
    let mut count = 0;
    loop {
        progress.check()?;
        let Some(h) = cur.read_header().map_err(|e| map_err(e, has_pw))? else { break };
        let name = name_of(&h.entry().filename);
        let size = h.entry().unpacked_size;
        let is_file = h.entry().is_file();
        progress.set_current(name.clone());
        cur = h.test().map_err(|e| match map_err(e, has_pw) {
            ArcError::Other(m) => ArcError::Other(format!("{name}：{m}")),
            o => o,
        })?;
        progress.add(size);
        if is_file {
            count += 1;
        }
    }
    Ok(count)
}
