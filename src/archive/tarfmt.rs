//! TAR 與單一串流壓縮（GZ / BZ2 / XZ / ZST），以及兩者的組合。

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;

use super::*;

fn is_tar(kind: Kind) -> bool {
    matches!(kind, Kind::Tar | Kind::TarGz | Kind::TarBz2 | Kind::TarXz | Kind::TarZst)
}

/// 依格式包上解壓縮器。
fn decoder<'a, R: Read + 'a>(kind: Kind, r: R) -> ArcResult<Box<dyn Read + 'a>> {
    let r = BufReader::with_capacity(1 << 16, r);
    Ok(match kind {
        Kind::Tar => Box::new(r),
        Kind::TarGz | Kind::Gz => Box::new(flate2::read::MultiGzDecoder::new(r)),
        Kind::TarBz2 | Kind::Bz2 => Box::new(bzip2::read::MultiBzDecoder::new(r)),
        Kind::TarXz | Kind::Xz => Box::new(liblzma::read::XzDecoder::new_multi_decoder(r)),
        Kind::TarZst | Kind::Zst => Box::new(zstd::stream::read::Decoder::with_buffer(r)?),
        k => return Err(ArcError::Unsupported(k.label().into())),
    })
}

/// 單一串流壓縮檔解開後的檔名（去掉副檔名）。
fn single_name(path: &Path) -> String {
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let lower = name.to_lowercase();
    for ext in [".gz", ".bz2", ".xz", ".zst"] {
        if lower.ends_with(ext) {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    format!("{name}.out")
}

fn unix_to_naive(secs: u64) -> Option<chrono::NaiveDateTime> {
    let dt = chrono::DateTime::from_timestamp(secs as i64, 0)?;
    Some(dt.with_timezone(&chrono::Local).naive_local())
}

/// gzip 檔尾記錄原始大小（mod 2^32）。
fn gz_size(path: &Path) -> u64 {
    use std::io::{Seek, SeekFrom};
    let Ok(mut f) = File::open(path) else { return 0 };
    let mut b = [0u8; 4];
    if f.seek(SeekFrom::End(-4)).is_ok() && f.read_exact(&mut b).is_ok() {
        u32::from_le_bytes(b) as u64
    } else {
        0
    }
}

fn tar_entry_name<R: Read>(e: &tar::Entry<'_, R>) -> String {
    let raw = e.path_bytes();
    let s = match std::str::from_utf8(&raw) {
        Ok(s) => s.to_string(),
        Err(_) => match crate::platform::system_legacy_encoding() {
            Some(enc) => enc.decode(&raw).0.into_owned(),
            None => String::from_utf8_lossy(&raw).into_owned(),
        },
    };
    normalize_name(&s)
}

pub fn list(path: &Path, kind: Kind) -> ArcResult<Vec<Entry>> {
    let meta_mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(system_time_to_naive);
    if !is_tar(kind) {
        let size = if kind == Kind::Gz { gz_size(path) } else { 0 };
        return Ok(vec![Entry { path: single_name(path), is_dir: false, size, modified: meta_mtime, encrypted: false }]);
    }
    let f = File::open(path)?;
    let mut ar = tar::Archive::new(decoder(kind, f)?);
    let mut out = Vec::new();
    for e in ar.entries()? {
        let e = e?;
        let name = tar_entry_name(&e);
        if name.is_empty() {
            continue;
        }
        let h = e.header();
        let et = h.entry_type();
        if !(et.is_file() || et.is_dir() || et.is_symlink() || et.is_hard_link() || et.is_contiguous()) {
            continue;
        }
        out.push(Entry {
            path: name,
            is_dir: et.is_dir(),
            size: h.size().unwrap_or(0),
            modified: h.mtime().ok().and_then(unix_to_naive),
            encrypted: false,
        });
    }
    Ok(out)
}

pub fn extract(path: &Path, kind: Kind, opts: &ExtractOptions, progress: &Progress) -> ArcResult<()> {
    let f = File::open(path)?;
    progress.total.store(f.metadata()?.len(), Ordering::Relaxed);
    let counted = ProgressReader { inner: f, progress };
    let mut dec = decoder(kind, counted)?;

    if !is_tar(kind) {
        let name = single_name(path);
        let Some(target) = opts.selection.target(opts.dest, &name) else { return Ok(()) };
        progress.set_current(target.display().to_string());
        let Some(target) = prepare_file(&target, opts.overwrite, progress)? else {
            return Ok(());
        };
        let mut out = BufWriter::new(File::create(&target)?);
        if let Err(e) = io::copy(&mut dec, &mut out).and_then(|_| out.flush()) {
            drop(out);
            let _ = fs::remove_file(&target);
            return Err(e.into());
        }
        return Ok(());
    }

    let mut ar = tar::Archive::new(dec);
    ar.set_preserve_mtime(true);
    ar.set_overwrite(true);
    for e in ar.entries()? {
        progress.check()?;
        let mut e = e?;
        let name = tar_entry_name(&e);
        let Some(target) = opts.selection.target(opts.dest, &name) else { continue };
        let et = e.header().entry_type();
        if et.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if !(et.is_file() || et.is_symlink() || et.is_hard_link() || et.is_contiguous()) {
            continue;
        }
        progress.set_current(target.display().to_string());
        let Some(target) = prepare_file(&target, opts.overwrite, progress)? else {
            continue;
        };
        if et.is_symlink() || et.is_hard_link() {
            // Windows 建立符號連結需要權限；失敗就略過，不中斷整個解壓縮。
            let _ = e.unpack(&target);
            continue;
        }
        if let Err(err) = e.unpack(&target) {
            if progress.is_cancelled() {
                return Err(ArcError::Cancelled);
            }
            return Err(ArcError::Other(format!("{name}：{err}")));
        }
    }
    Ok(())
}

pub fn test(path: &Path, kind: Kind, progress: &Progress) -> ArcResult<usize> {
    let f = File::open(path)?;
    progress.total.store(f.metadata()?.len(), Ordering::Relaxed);
    let counted = ProgressReader { inner: f, progress };
    let mut dec = decoder(kind, counted)?;
    if !is_tar(kind) {
        progress.set_current(single_name(path));
        io::copy(&mut dec, &mut io::sink())?;
        return Ok(1);
    }
    let mut ar = tar::Archive::new(dec);
    let mut count = 0;
    for e in ar.entries()? {
        progress.check()?;
        let mut e = e?;
        let name = tar_entry_name(&e);
        progress.set_current(name.clone());
        io::copy(&mut e, &mut io::sink()).map_err(|err| ArcError::Other(format!("{name}：{err}")))?;
        if e.header().entry_type().is_file() {
            count += 1;
        }
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// 壓縮
// ---------------------------------------------------------------------------

enum Enc<W: Write> {
    Plain(W),
    Gz(flate2::write::GzEncoder<W>),
    Bz(bzip2::write::BzEncoder<W>),
    Xz(liblzma::write::XzEncoder<W>),
    Zst(zstd::stream::write::Encoder<'static, W>),
}

impl<W: Write> Enc<W> {
    fn new(kind: Kind, w: W, level: Level) -> ArcResult<Self> {
        let n = level.n();
        Ok(match kind {
            Kind::Tar => Enc::Plain(w),
            Kind::TarGz => Enc::Gz(flate2::write::GzEncoder::new(w, flate2::Compression::new(n))),
            Kind::TarBz2 => Enc::Bz(bzip2::write::BzEncoder::new(w, bzip2::Compression::new(n.max(1)))),
            Kind::TarXz => Enc::Xz(liblzma::write::XzEncoder::new(w, n)),
            Kind::TarZst => {
                let lv = match level {
                    Level::Store | Level::Fastest => 1,
                    Level::Fast => 3,
                    Level::Normal => 6,
                    Level::Good => 12,
                    Level::Best => 19,
                };
                Enc::Zst(zstd::stream::write::Encoder::new(w, lv)?)
            }
            k => return Err(ArcError::Unsupported(k.label().into())),
        })
    }

    fn finish(self) -> io::Result<W> {
        match self {
            Enc::Plain(w) => Ok(w),
            Enc::Gz(e) => e.finish(),
            Enc::Bz(e) => e.finish(),
            Enc::Xz(e) => e.finish(),
            Enc::Zst(e) => e.finish(),
        }
    }
}

impl<W: Write> Write for Enc<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Enc::Plain(w) => w.write(buf),
            Enc::Gz(e) => e.write(buf),
            Enc::Bz(e) => e.write(buf),
            Enc::Xz(e) => e.write(buf),
            Enc::Zst(e) => e.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Enc::Plain(w) => w.flush(),
            Enc::Gz(e) => e.flush(),
            Enc::Bz(e) => e.flush(),
            Enc::Xz(e) => e.flush(),
            Enc::Zst(e) => e.flush(),
        }
    }
}

fn out_kind(f: OutFormat) -> Kind {
    match f {
        OutFormat::TarGz => Kind::TarGz,
        OutFormat::TarBz2 => Kind::TarBz2,
        OutFormat::TarXz => Kind::TarXz,
        OutFormat::TarZst => Kind::TarZst,
        _ => Kind::Tar,
    }
}

pub fn compress(items: &[SourceItem], dest: &Path, format: OutFormat, level: Level, progress: &Progress) -> ArcResult<()> {
    let out = BufWriter::new(File::create(dest)?);
    let enc = Enc::new(out_kind(format), out, level)?;
    let mut b = tar::Builder::new(enc);
    b.follow_symlinks(false);
    for it in items {
        progress.check()?;
        let meta = fs::metadata(&it.abs)?;
        let mut h = tar::Header::new_gnu();
        h.set_metadata_in_mode(&meta, tar::HeaderMode::Complete);
        if it.is_dir {
            h.set_entry_type(tar::EntryType::Directory);
            h.set_size(0);
            b.append_data(&mut h, format!("{}/", it.name), io::empty())?;
            continue;
        }
        progress.set_current(it.abs.display().to_string());
        h.set_size(meta.len());
        let f = File::open(&it.abs)?;
        let r = ProgressReader { inner: BufReader::new(f), progress };
        b.append_data(&mut h, &it.name, r).map_err(|e| if progress.is_cancelled() { ArcError::Cancelled } else { e.into() })?;
    }
    let enc = b.into_inner()?;
    let mut w = enc.finish()?;
    w.flush()?;
    Ok(())
}

pub fn delete(path: &Path, kind: Kind, sel: &Selection, progress: &Progress) -> ArcResult<()> {
    let tmp = tmp_path_for(path);
    let result = (|| -> ArcResult<()> {
        let f = File::open(path)?;
        progress.total.store(f.metadata()?.len(), Ordering::Relaxed);
        let counted = ProgressReader { inner: f, progress };
        let mut ar = tar::Archive::new(decoder(kind, counted)?);
        let out = BufWriter::new(File::create(&tmp)?);
        let mut b = tar::Builder::new(Enc::new(kind, out, Level::Normal)?);
        for e in ar.entries()? {
            progress.check()?;
            let e = e?;
            let name = tar_entry_name(&e);
            if sel.matches(&name) {
                continue;
            }
            let mut h = e.header().clone();
            let path_buf = e.path()?.into_owned();
            let et = h.entry_type();
            if et.is_symlink() || et.is_hard_link() {
                if let Some(link) = e.link_name()? {
                    let link = link.into_owned();
                    b.append_link(&mut h, &path_buf, &link)?;
                }
            } else if et.is_file() || et.is_dir() || et.is_contiguous() {
                b.append_data(&mut h, &path_buf, e)?;
            }
        }
        let enc = b.into_inner()?;
        enc.finish()?.flush()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    replace_with(path, &tmp)
}
