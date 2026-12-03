//! 分割壓縮檔（name.7z.001、name.7z.002 …）：讀取時串接，壓縮後切割。

use crate::i18n::tr;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::{ArcResult, Progress};

/// 回傳某個 .001 檔對應的所有分割檔（依序，遇到缺號即停止）。
pub fn volume_paths(first: &Path) -> Vec<PathBuf> {
    let s = first.to_string_lossy().to_string();
    let base = &s[..s.len() - 3];
    let mut out = Vec::new();
    for i in 1..10000 {
        let p = PathBuf::from(format!("{base}{i:03}"));
        if p.exists() {
            out.push(p);
        } else {
            break;
        }
    }
    out
}

/// 把多個分割檔當成一個連續的檔案讀取。
pub struct MultiReader {
    files: Vec<File>,
    /// 每個分割檔的起始位置
    starts: Vec<u64>,
    total: u64,
    pos: u64,
}

impl MultiReader {
    pub fn open(first: &Path) -> io::Result<Self> {
        let paths = volume_paths(first);
        if paths.is_empty() {
            return Err(io::Error::new(io::ErrorKind::NotFound, tr("找不到分割檔", "Volume file not found")));
        }
        let mut files = Vec::new();
        let mut starts = Vec::new();
        let mut total = 0;
        for p in paths {
            let f = File::open(&p)?;
            starts.push(total);
            total += f.metadata()?.len();
            files.push(f);
        }
        Ok(Self { files, starts, total, pos: 0 })
    }

    fn index_of(&self, pos: u64) -> usize {
        match self.starts.binary_search(&pos) {
            Ok(i) => i,
            Err(i) => i - 1,
        }
    }
}

impl Read for MultiReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.total || buf.is_empty() {
            return Ok(0);
        }
        let i = self.index_of(self.pos);
        let off = self.pos - self.starts[i];
        let end = self.starts.get(i + 1).copied().unwrap_or(self.total);
        let max = ((end - self.pos) as usize).min(buf.len());
        let f = &mut self.files[i];
        f.seek(SeekFrom::Start(off))?;
        let n = f.read(&mut buf[..max])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for MultiReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new = match pos {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(d) => self.total as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if new < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = new as u64;
        Ok(self.pos)
    }
}

/// 把 `src` 切成 `dest.001`、`dest.002` …，每個最多 `size` 位元組。
pub fn split_file(src: &Path, dest: &Path, size: u64, progress: &Progress) -> ArcResult<()> {
    let mut r = BufReader::new(File::open(src)?);
    let base = dest.to_string_lossy().to_string();
    // 清掉舊的同名分割檔
    for old in volume_paths(Path::new(&format!("{base}.001"))) {
        let _ = fs::remove_file(old);
    }
    let mut idx = 1;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let mut written = 0u64;
        let mut out: Option<BufWriter<File>> = None;
        while written < size {
            progress.check()?;
            let want = ((size - written) as usize).min(buf.len());
            let n = r.read(&mut buf[..want])?;
            if n == 0 {
                break;
            }
            if out.is_none() {
                out = Some(BufWriter::new(File::create(format!("{base}.{idx:03}"))?));
            }
            out.as_mut().unwrap().write_all(&buf[..n])?;
            written += n as u64;
        }
        match out {
            Some(mut w) => {
                w.flush()?;
                idx += 1;
                if written < size {
                    break;
                }
            }
            None => break,
        }
    }
    Ok(())
}
