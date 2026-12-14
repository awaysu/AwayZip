use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter};
use std::path::Path;
use std::sync::atomic::Ordering;

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::*;

fn map_err(e: ZipError, has_password: bool) -> ArcError {
    match e {
        ZipError::UnsupportedArchive(m) if m == ZipError::PASSWORD_REQUIRED => ArcError::Password { wrong: false },
        ZipError::InvalidPassword => ArcError::Password { wrong: has_password },
        ZipError::Io(io) => io.into(),
        other => ArcError::Other(trf!("ZIP 錯誤：{other}", "ZIP error: {other}")),
    }
}

fn open(path: &Path) -> ArcResult<ZipArchive<BufReader<File>>> {
    let f = File::open(path)?;
    ZipArchive::new(BufReader::new(f)).map_err(|e| map_err(e, false))
}

/// 檔名解碼：UTF-8 優先；不是 UTF-8 時，Windows 依系統字碼頁（例如繁中 Big5）解碼。
fn decode_name(raw: &[u8], fallback: &str) -> String {
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    if let Some(enc) = crate::platform::system_legacy_encoding() {
        let (s, _, had_errors) = enc.decode(raw);
        if !had_errors {
            return s.into_owned();
        }
    }
    fallback.to_string()
}

fn entry_name<R: io::Read>(f: &zip::read::ZipFile<'_, R>) -> String {
    let fallback = f.name().map(|c| c.into_owned()).unwrap_or_default();
    normalize_name(&decode_name(f.name_raw(), &fallback))
}

fn to_naive(dt: Option<zip::DateTime>) -> Option<NaiveDateTime> {
    let dt = dt?;
    NaiveDate::from_ymd_opt(dt.year() as i32, dt.month() as u32, dt.day() as u32)?.and_hms_opt(
        dt.hour() as u32,
        dt.minute() as u32,
        dt.second() as u32,
    )
}

pub fn list(path: &Path, _password: Option<&str>) -> ArcResult<Vec<Entry>> {
    let mut ar = open(path)?;
    let mut out = Vec::with_capacity(ar.len());
    for i in 0..ar.len() {
        let f = ar.by_index_raw(i).map_err(|e| map_err(e, false))?;
        let name = entry_name(&f);
        if name.is_empty() {
            continue;
        }
        out.push(Entry {
            path: name,
            is_dir: f.is_dir(),
            size: f.size(),
            modified: to_naive(f.last_modified()),
            encrypted: f.encrypted(),
        });
    }
    Ok(out)
}

fn open_entry<'a>(
    ar: &'a mut ZipArchive<BufReader<File>>,
    i: usize,
    password: Option<&str>,
) -> ArcResult<zip::read::ZipFile<'a, BufReader<File>>> {
    let encrypted = ar.by_index_raw(i).map(|f| f.encrypted()).unwrap_or(false);
    if encrypted {
        let Some(pw) = password.filter(|p| !p.is_empty()) else {
            return Err(ArcError::Password { wrong: false });
        };
        ar.by_index_decrypt(i, pw.as_bytes()).map_err(|e| map_err(e, true))
    } else {
        ar.by_index(i).map_err(|e| map_err(e, false))
    }
}

/// 加密項目讀取時若校驗失敗，多半是密碼錯誤。
fn read_err(e: io::Error, encrypted: bool) -> ArcError {
    if encrypted && e.kind() != io::ErrorKind::Interrupted {
        ArcError::Password { wrong: true }
    } else {
        e.into()
    }
}

pub fn extract(path: &Path, opts: &ExtractOptions, progress: &Progress) -> ArcResult<()> {
    let mut ar = open(path)?;
    // 先算總量
    let mut total = 0u64;
    let mut plan = Vec::new();
    for i in 0..ar.len() {
        let f = ar.by_index_raw(i).map_err(|e| map_err(e, false))?;
        let name = entry_name(&f);
        if let Some(target) = opts.selection.target(opts.dest, &name) {
            if !f.is_dir() {
                total += f.size();
            }
            plan.push((i, target, f.is_dir(), to_naive(f.last_modified()), f.encrypted(), f.unix_mode()));
        }
    }
    progress.total.store(total, Ordering::Relaxed);

    for (i, target, is_dir, mtime, encrypted, _mode) in plan {
        progress.check()?;
        if is_dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        progress.set_current(target.display().to_string());
        let Some(target) = prepare_file(&target, opts.overwrite, progress)? else {
            let f = ar.by_index_raw(i).map_err(|e| map_err(e, false))?;
            progress.add(f.size());
            continue;
        };
        let mut f = open_entry(&mut ar, i, opts.password)?;
        let out = File::create(&target)?;
        let mut w = ProgressWriter { inner: BufWriter::new(out), progress };
        if let Err(e) = io::copy(&mut f, &mut w).and_then(|_| io::Write::flush(&mut w)) {
            drop(w);
            let _ = fs::remove_file(&target);
            return Err(read_err(e, encrypted));
        }
        drop(w);
        set_mtime(&target, mtime);
        #[cfg(unix)]
        if let Some(mode) = _mode {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o7777));
        }
    }
    Ok(())
}

pub fn test(path: &Path, password: Option<&str>, progress: &Progress) -> ArcResult<usize> {
    let mut ar = open(path)?;
    let mut total = 0;
    for i in 0..ar.len() {
        total += ar.by_index_raw(i).map(|f| f.size()).unwrap_or(0);
    }
    progress.total.store(total, Ordering::Relaxed);
    let mut count = 0;
    for i in 0..ar.len() {
        progress.check()?;
        let (is_dir, encrypted, name) = {
            let f = ar.by_index_raw(i).map_err(|e| map_err(e, false))?;
            (f.is_dir(), f.encrypted(), entry_name(&f))
        };
        if is_dir {
            continue;
        }
        progress.set_current(name.clone());
        let mut f = open_entry(&mut ar, i, password)?;
        let mut sink = ProgressWriter { inner: io::sink(), progress };
        io::copy(&mut f, &mut sink).map_err(|e| match read_err(e, encrypted) {
            ArcError::Other(m) => ArcError::Other(format!("{name}：{m}")),
            o => o,
        })?;
        count += 1;
    }
    Ok(count)
}

fn zip_time(t: Option<std::time::SystemTime>) -> Option<zip::DateTime> {
    let n = system_time_to_naive(t?)?;
    zip::DateTime::from_date_and_time(
        n.year().clamp(1980, 2107) as u16,
        n.month() as u8,
        n.day() as u8,
        n.hour() as u8,
        n.minute() as u8,
        n.second() as u8,
    )
    .ok()
}

pub fn compress(items: &[SourceItem], dest: &Path, level: Level, progress: &Progress) -> ArcResult<()> {
    let out = File::create(dest)?;
    let mut zw = ZipWriter::new(BufWriter::new(out));
    let base = if level == Level::Store {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        let lv = match level {
            Level::Fastest => 1,
            Level::Fast => 3,
            Level::Normal => 6,
            Level::Good => 8,
            _ => 9,
        };
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(lv))
    };
    for it in items {
        progress.check()?;
        let mut opts = base;
        if let Some(dt) = zip_time(it.modified) {
            opts = opts.last_modified_time(dt);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(m) = fs::metadata(&it.abs) {
                opts = opts.unix_permissions(m.permissions().mode());
            }
        }
        if it.is_dir {
            zw.add_directory(format!("{}/", it.name), opts).map_err(|e| map_err(e, false))?;
            continue;
        }
        progress.set_current(it.abs.display().to_string());
        opts = opts.large_file(it.size >= 0xFFFF_0000);
        zw.start_file(it.name.as_str(), opts).map_err(|e| map_err(e, false))?;
        let f = File::open(&it.abs)?;
        let mut r = ProgressReader { inner: BufReader::new(f), progress };
        io::copy(&mut r, &mut zw)?;
    }
    zw.finish().map_err(|e| map_err(e, false))?;
    Ok(())
}

pub fn delete(path: &Path, sel: &Selection, progress: &Progress) -> ArcResult<()> {
    let mut ar = open(path)?;
    let tmp = tmp_path_for(path);
    let result = (|| -> ArcResult<()> {
        let out = File::create(&tmp)?;
        let mut zw = ZipWriter::new(BufWriter::new(out));
        for i in 0..ar.len() {
            progress.check()?;
            let f = ar.by_index_raw(i).map_err(|e| map_err(e, false))?;
            let name = entry_name(&f);
            if sel.matches(&name) {
                continue;
            }
            zw.raw_copy_file(f).map_err(|e| map_err(e, false))?;
        }
        zw.finish().map_err(|e| map_err(e, false))?;
        Ok(())
    })();
    drop(ar);
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    replace_with(path, &tmp)
}
