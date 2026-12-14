use std::fs::{self, File};
use crate::i18n::tr;
use std::io::{self, BufReader, BufWriter, Read, Seek};
use std::path::Path;
use std::sync::atomic::Ordering;

use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{Archive, ArchiveEntry, ArchiveReader, ArchiveWriter, EncoderConfiguration, EncoderMethod, Password};

use super::multivol::MultiReader;
use super::*;

fn map_err(e: sevenz_rust2::Error, has_password: bool) -> ArcError {
    use sevenz_rust2::Error as E;
    match e {
        E::PasswordRequired => ArcError::Password { wrong: false },
        E::MaybeBadPassword(_) => ArcError::Password { wrong: has_password },
        E::ChecksumVerificationFailed if has_password => ArcError::Password { wrong: true },
        E::Io(io, _) | E::FileOpen(io, _) => io.into(),
        other => ArcError::Other(trf!("7z 錯誤：{other}", "7z error: {other}")),
    }
}

trait Source: Read + Seek {}
impl<T: Read + Seek> Source for T {}

fn open_source(path: &Path) -> ArcResult<Box<dyn Source>> {
    let name = path.to_string_lossy().to_lowercase();
    if name.ends_with(".7z.001") {
        Ok(Box::new(BufReader::new(MultiReader::open(path)?)))
    } else {
        Ok(Box::new(BufReader::new(File::open(path)?)))
    }
}

fn pw(password: Option<&str>) -> Password {
    match password {
        Some(p) if !p.is_empty() => Password::new(p),
        _ => Password::empty(),
    }
}

fn nt_to_naive(t: sevenz_rust2::NtTime) -> Option<chrono::NaiveDateTime> {
    let ticks: u64 = t.into();
    if ticks == 0 {
        return None;
    }
    let secs = (ticks / 10_000_000) as i64 - 11_644_473_600;
    let dt = chrono::DateTime::from_timestamp(secs, 0)?;
    Some(dt.with_timezone(&chrono::Local).naive_local())
}

fn to_entry(e: &ArchiveEntry, encrypted: bool) -> Entry {
    Entry {
        path: normalize_name(&e.name),
        is_dir: e.is_directory,
        size: e.size,
        modified: if e.has_last_modified_date { nt_to_naive(e.last_modified_date) } else { None },
        encrypted,
    }
}

pub fn list(path: &Path, password: Option<&str>) -> ArcResult<Vec<Entry>> {
    let mut src = open_source(path)?;
    let has_pw = password.is_some_and(|p| !p.is_empty());
    let ar = Archive::read(&mut src, &pw(password)).map_err(|e| map_err(e, has_pw))?;
    Ok(ar
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.is_anti_item)
        .map(|(i, f)| to_entry(f, ar.is_file_encrypted(i)))
        .filter(|e| !e.path.is_empty())
        .collect())
}

fn open_reader(path: &Path, password: Option<&str>) -> ArcResult<ArchiveReader<Box<dyn Source>>> {
    let src = open_source(path)?;
    let has_pw = password.is_some_and(|p| !p.is_empty());
    let mut r = ArchiveReader::new(src, pw(password)).map_err(|e| map_err(e, has_pw))?;
    r.set_thread_count(std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1).min(8));
    Ok(r)
}

fn any_encrypted(r: &ArchiveReader<Box<dyn Source>>) -> bool {
    let ar = r.archive();
    (0..ar.files.len()).any(|i| ar.is_file_encrypted(i))
}

pub fn extract(path: &Path, opts: &ExtractOptions, progress: &Progress) -> ArcResult<()> {
    let mut reader = open_reader(path, opts.password)?;
    let has_pw = opts.password.is_some_and(|p| !p.is_empty());
    if any_encrypted(&reader) && !has_pw {
        return Err(ArcError::Password { wrong: false });
    }
    let total: u64 = reader
        .archive()
        .files
        .iter()
        .filter(|f| !f.is_directory && opts.selection.matches(&normalize_name(&f.name)))
        .map(|f| f.size)
        .sum();
    progress.total.store(total, Ordering::Relaxed);

    let mut failure: Option<ArcError> = None;
    let r = reader.for_each_entries(|entry, data| {
        if progress.is_cancelled() {
            failure = Some(ArcError::Cancelled);
            return Ok(false);
        }
        let name = normalize_name(&entry.name);
        let Some(target) = opts.selection.target(opts.dest, &name) else {
            return Ok(true);
        };
        let mtime = if entry.has_last_modified_date { nt_to_naive(entry.last_modified_date) } else { None };
        let step = (|| -> ArcResult<()> {
            if entry.is_directory {
                fs::create_dir_all(&target)?;
                return Ok(());
            }
            progress.set_current(target.display().to_string());
            let Some(target) = prepare_file(&target, opts.overwrite, progress)? else {
                let mut sink = ProgressWriter { inner: io::sink(), progress };
                io::copy(data, &mut sink)?;
                return Ok(());
            };
            let out = File::create(&target)?;
            let mut w = ProgressWriter { inner: BufWriter::new(out), progress };
            let res = io::copy(data, &mut w).and_then(|_| io::Write::flush(&mut w));
            drop(w);
            if let Err(e) = res {
                let _ = fs::remove_file(&target);
                return Err(e.into());
            }
            set_mtime(&target, mtime);
            Ok(())
        })();
        match step {
            Ok(()) => Ok(true),
            Err(e) => {
                failure = Some(e);
                Err(sevenz_rust2::Error::Other("aborted".into()))
            }
        }
    });
    if let Some(f) = failure {
        return Err(f);
    }
    r.map_err(|e| map_err(e, has_pw))
}

pub fn test(path: &Path, password: Option<&str>, progress: &Progress) -> ArcResult<usize> {
    let mut reader = open_reader(path, password)?;
    let has_pw = password.is_some_and(|p| !p.is_empty());
    if any_encrypted(&reader) && !has_pw {
        return Err(ArcError::Password { wrong: false });
    }
    progress
        .total
        .store(reader.archive().files.iter().map(|f| f.size).sum(), Ordering::Relaxed);
    let mut count = 0;
    let mut cancelled = false;
    let r = reader.for_each_entries(|entry, data| {
        if progress.is_cancelled() {
            cancelled = true;
            return Ok(false);
        }
        if !entry.is_directory {
            progress.set_current(entry.name.clone());
            let mut sink = ProgressWriter { inner: io::sink(), progress };
            io::copy(data, &mut sink).map_err(|e| sevenz_rust2::Error::Io(e, entry.name.clone().into()))?;
            count += 1;
        }
        Ok(true)
    });
    if cancelled {
        return Err(ArcError::Cancelled);
    }
    r.map_err(|e| map_err(e, has_pw))?;
    Ok(count)
}

fn methods(level: Level, password: Option<&str>) -> Vec<EncoderConfiguration> {
    let mut v: Vec<EncoderConfiguration> = Vec::new();
    if let Some(p) = password.filter(|p| !p.is_empty()) {
        v.push(AesEncoderOptions::new(Password::new(p)).into());
    }
    if level == Level::Store {
        v.push(EncoderMethod::COPY.into());
    } else {
        let threads = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1).min(8);
        let opt = if threads > 1 {
            Lzma2Options::from_level_mt(level.n(), threads, 0)
        } else {
            Lzma2Options::from_level(level.n())
        };
        v.push(opt.into());
    }
    v
}

pub fn compress(
    items: &[SourceItem],
    dest: &Path,
    level: Level,
    password: Option<&str>,
    progress: &Progress,
) -> ArcResult<()> {
    let out = File::create(dest)?;
    let mut w = ArchiveWriter::new(BufWriter::new(out)).map_err(|e| map_err(e, false))?;
    w.set_content_methods(methods(level, password));
    w.set_encrypt_header(password.is_some_and(|p| !p.is_empty()));
    for it in items {
        progress.check()?;
        let entry = ArchiveEntry::from_path(&it.abs, it.name.clone());
        if it.is_dir {
            w.push_archive_entry::<File>(entry, None).map_err(|e| map_err(e, false))?;
            continue;
        }
        progress.set_current(it.abs.display().to_string());
        let f = File::open(&it.abs)?;
        let r = ProgressReader { inner: BufReader::new(f), progress };
        if let Err(e) = w.push_archive_entry(entry, Some(r)) {
            return Err(if progress.is_cancelled() { ArcError::Cancelled } else { map_err(e, false) });
        }
    }
    w.finish()?;
    Ok(())
}

pub fn delete(path: &Path, sel: &Selection, password: Option<&str>, progress: &Progress) -> ArcResult<()> {
    let name = path.to_string_lossy().to_lowercase();
    if name.ends_with(".7z.001") {
        return Err(ArcError::Unsupported(tr("分割的 7z 壓縮檔不支援刪除內容", "Deleting items from split 7z archives is not supported").into()));
    }
    let mut reader = open_reader(path, password)?;
    let has_pw = password.is_some_and(|p| !p.is_empty());
    if any_encrypted(&reader) && !has_pw {
        return Err(ArcError::Password { wrong: false });
    }
    progress
        .total
        .store(reader.archive().files.iter().map(|f| f.size).sum(), Ordering::Relaxed);
    let tmp = tmp_path_for(path);
    let result = (|| -> ArcResult<()> {
        let out = File::create(&tmp)?;
        let mut w = ArchiveWriter::new(BufWriter::new(out)).map_err(|e| map_err(e, false))?;
        w.set_content_methods(methods(Level::Normal, password));
        w.set_encrypt_header(has_pw);
        let mut failure: Option<ArcError> = None;
        let r = reader.for_each_entries(|entry, data| {
            if progress.is_cancelled() {
                failure = Some(ArcError::Cancelled);
                return Ok(false);
            }
            let n = normalize_name(&entry.name);
            if sel.matches(&n) || entry.is_anti_item {
                return Ok(true);
            }
            let e = entry.clone();
            let res = if entry.is_directory || !entry.has_stream {
                w.push_archive_entry::<&mut dyn Read>(e, None).map(|_| ())
            } else {
                let r = ProgressReader { inner: data, progress };
                w.push_archive_entry(e, Some(r)).map(|_| ())
            };
            res.map(|_| true)
        });
        if let Some(f) = failure {
            return Err(f);
        }
        r.map_err(|e| map_err(e, has_pw))?;
        w.finish()?;
        Ok(())
    })();
    drop(reader);
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    replace_with(path, &tmp)
}
