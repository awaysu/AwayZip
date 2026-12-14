//! 壓縮檔核心：格式判斷、列出內容、解壓縮、測試、壓縮、刪除內容。

pub mod iso;
pub mod multivol;
pub mod rar;
pub mod sevenz;
pub mod tarfmt;
pub mod zipfmt;

use crate::i18n::tr;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use chrono::NaiveDateTime;

/// 壓縮檔內的一個項目。`path` 以 `/` 分隔，不含結尾的 `/`。
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<NaiveDateTime>,
    pub encrypted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    Gz,
    Bz2,
    Xz,
    Zst,
    Rar,
    Iso,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Zip => "ZIP",
            Kind::SevenZ => "7z",
            Kind::Tar => "TAR",
            Kind::TarGz => "TAR.GZ",
            Kind::TarBz2 => "TAR.BZ2",
            Kind::TarXz => "TAR.XZ",
            Kind::TarZst => "TAR.ZST",
            Kind::Gz => "GZ",
            Kind::Bz2 => "BZ2",
            Kind::Xz => "XZ",
            Kind::Zst => "ZST",
            Kind::Rar => "RAR",
            Kind::Iso => "ISO",
        }
    }

    /// 是否支援刪除壓縮檔內的項目。
    pub fn can_delete_entries(self) -> bool {
        matches!(
            self,
            Kind::Zip | Kind::SevenZ | Kind::Tar | Kind::TarGz | Kind::TarBz2 | Kind::TarXz | Kind::TarZst
        )
    }
}

/// 依檔名（必要時再看檔頭）判斷壓縮檔格式。
pub fn detect(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    if let Some(k) = detect_by_name(&name) {
        return Some(k);
    }
    // 沒有可辨識的副檔名時才讀檔頭，避免左側清單每次都開檔。
    None
}

pub fn detect_by_name(name: &str) -> Option<Kind> {
    let n = name.to_lowercase();
    let ends = |s: &str| n.ends_with(s);
    Some(if ends(".tar.gz") || ends(".tgz") {
        Kind::TarGz
    } else if ends(".tar.bz2") || ends(".tbz2") || ends(".tbz") {
        Kind::TarBz2
    } else if ends(".tar.xz") || ends(".txz") {
        Kind::TarXz
    } else if ends(".tar.zst") || ends(".tzst") {
        Kind::TarZst
    } else if ends(".zip") || ends(".jar") || ends(".apk") {
        Kind::Zip
    } else if ends(".7z") || ends(".7z.001") {
        Kind::SevenZ
    } else if ends(".tar") {
        Kind::Tar
    } else if ends(".gz") {
        Kind::Gz
    } else if ends(".bz2") {
        Kind::Bz2
    } else if ends(".xz") {
        Kind::Xz
    } else if ends(".zst") {
        Kind::Zst
    } else if ends(".rar") {
        Kind::Rar
    } else if ends(".iso") {
        Kind::Iso
    } else {
        return None;
    })
}

/// 讀檔頭判斷格式（用於副檔名不明的情況，例如拖放或右鍵）。
pub fn detect_by_magic(path: &Path) -> Option<Kind> {
    let mut f = fs::File::open(path).ok()?;
    let mut buf = [0u8; 264];
    let n = f.read(&mut buf).ok()?;
    let b = &buf[..n];
    if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") {
        Some(Kind::Zip)
    } else if b.starts_with(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
        Some(Kind::SevenZ)
    } else if b.starts_with(b"Rar!\x1a\x07") {
        Some(Kind::Rar)
    } else if b.starts_with(&[0x1f, 0x8b]) {
        Some(Kind::Gz)
    } else if b.starts_with(b"BZh") {
        Some(Kind::Bz2)
    } else if b.starts_with(&[0xFD, b'7', b'z', b'X', b'Z', 0]) {
        Some(Kind::Xz)
    } else if b.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        Some(Kind::Zst)
    } else if n >= 262 && &b[257..262] == b"ustar" {
        Some(Kind::Tar)
    } else {
        None
    }
}

pub fn detect_any(path: &Path) -> Option<Kind> {
    detect(path).or_else(|| detect_by_magic(path))
}

// ---------------------------------------------------------------------------
// 錯誤
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum ArcError {
    /// 需要密碼（`wrong` = 已給密碼但不正確）。
    Password { wrong: bool },
    Cancelled,
    Unsupported(String),
    Other(String),
}

impl fmt::Display for ArcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArcError::Password { wrong: false } => f.write_str(tr("需要密碼", "Password required")),
            ArcError::Password { wrong: true } => f.write_str(tr("密碼錯誤", "Wrong password")),
            ArcError::Cancelled => f.write_str(tr("已取消", "Cancelled")),
            ArcError::Unsupported(s) => f.write_str(&trf!("不支援：{s}", "Not supported: {s}")),
            ArcError::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for ArcError {}

impl From<io::Error> for ArcError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::Interrupted && e.to_string() == CANCEL_MSG {
            ArcError::Cancelled
        } else {
            ArcError::Other(e.to_string())
        }
    }
}

impl From<walkdir::Error> for ArcError {
    fn from(e: walkdir::Error) -> Self {
        ArcError::Other(e.to_string())
    }
}

pub type ArcResult<T> = Result<T, ArcError>;

const CANCEL_MSG: &str = "awayzip-cancelled";

pub fn cancelled_io() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, CANCEL_MSG)
}

// ---------------------------------------------------------------------------
// 進度
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Progress {
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub current: Mutex<String>,
    pub cancel: AtomicBool,
    /// 等使用者回答同名檔案問題所花的毫秒數（計算經過時間時要扣掉）
    pub waited_ms: AtomicU64,
    ask: Mutex<AskState>,
    answered: Condvar,
}

/// 目的地已經有同名檔案，等使用者決定。
#[derive(Clone, Debug)]
pub struct Conflict {
    pub target: PathBuf,
    /// 選「取新名稱」時會用的路徑（xxx_1.xxx）
    pub renamed: PathBuf,
}

#[derive(Default)]
struct AskState {
    pending: Option<Conflict>,
    answer: Option<Overwrite>,
    /// 「後續檔案都…」選的方式，對同一次工作之後的檔案都有效
    rest: Option<Overwrite>,
}

impl Progress {
    pub fn set_current(&self, s: impl Into<String>) {
        if let Ok(mut c) = self.current.lock() {
            *c = s.into();
        }
    }
    pub fn add(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
    }
    pub fn check(&self) -> ArcResult<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(ArcError::Cancelled)
        } else {
            Ok(())
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// 介面用：目前等待使用者決定的同名檔案。
    pub fn conflict(&self) -> Option<Conflict> {
        self.ask.lock().ok()?.pending.clone()
    }

    /// 介面用：回答目前的同名檔案問題；`rest` = 後續檔案都照這個方式處理。
    pub fn answer(&self, how: Overwrite, rest: bool) {
        if let Ok(mut a) = self.ask.lock()
            && a.pending.take().is_some()
        {
            a.answer = Some(how);
            if rest {
                a.rest = Some(how);
            }
            self.answered.notify_all();
        }
    }

    /// 工作執行緒用：停下來等使用者決定同名檔案要怎麼處理。
    fn ask_overwrite(&self, target: &Path) -> ArcResult<Overwrite> {
        let poisoned = || ArcError::Other("lock poisoned".into());
        let mut a = self.ask.lock().map_err(|_| poisoned())?;
        if let Some(how) = a.rest {
            return Ok(how);
        }
        a.answer = None;
        a.pending = Some(Conflict { target: target.to_path_buf(), renamed: numbered_path(target) });
        let started = Instant::now();
        let how = loop {
            if let Some(how) = a.answer.take() {
                break Ok(how);
            }
            if self.is_cancelled() {
                a.pending = None;
                break Err(ArcError::Cancelled);
            }
            a = self.answered.wait_timeout(a, Duration::from_millis(100)).map_err(|_| poisoned())?.0;
        };
        self.waited_ms.fetch_add(started.elapsed().as_millis() as u64, Ordering::Relaxed);
        how
    }
}

/// 讀取時累計進度並檢查取消。
pub struct ProgressReader<'a, R> {
    pub inner: R,
    pub progress: &'a Progress,
}

impl<R: Read> Read for ProgressReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.progress.is_cancelled() {
            return Err(cancelled_io());
        }
        let n = self.inner.read(buf)?;
        self.progress.add(n as u64);
        Ok(n)
    }
}

/// 寫入時累計進度並檢查取消。
pub struct ProgressWriter<'a, W> {
    pub inner: W,
    pub progress: &'a Progress,
}

impl<W: Write> Write for ProgressWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.progress.is_cancelled() {
            return Err(cancelled_io());
        }
        let n = self.inner.write(buf)?;
        self.progress.add(n as u64);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

// ---------------------------------------------------------------------------
// 解壓縮的選項與共用工具
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// 每遇到同名檔案就詢問
    Ask,
    Overwrite,
    Skip,
    /// 取新名稱（xxx_1.xxx）
    Rename,
}

/// 解壓縮時要選哪些項目、要去掉哪個前綴。
#[derive(Clone, Debug, Default)]
pub struct Selection {
    /// 空 = 全部。否則為選取的項目路徑（資料夾會包含其下所有內容）。
    pub items: Vec<String>,
    /// 解出時要去掉的路徑前綴（壓縮檔內目前所在的資料夾，例如 `docs/`）。
    pub strip_prefix: String,
}

impl Selection {
    pub fn all() -> Self {
        Self::default()
    }

    pub fn matches(&self, path: &str) -> bool {
        if self.items.is_empty() {
            return true;
        }
        self.items.iter().any(|it| {
            path == it || (path.len() > it.len() && path.starts_with(it.as_str()) && path.as_bytes()[it.len()] == b'/')
        })
    }

    /// 回傳解出後的相對路徑；不符合或不安全時回傳 None。
    pub fn target(&self, dest: &Path, path: &str) -> Option<PathBuf> {
        if !self.matches(path) {
            return None;
        }
        let rel = path.strip_prefix(self.strip_prefix.as_str()).unwrap_or(path);
        safe_join(dest, rel)
    }
}

/// 把壓縮檔內的路徑安全地接到目的資料夾下（拒絕 `..`、絕對路徑、磁碟代號）。
pub fn safe_join(dest: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', "/");
    let mut out = dest.to_path_buf();
    let mut any = false;
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return None;
        }
        let cleaned = sanitize_component(part);
        if cleaned.is_empty() {
            continue;
        }
        // 再確認一次不是根目錄或磁碟前綴
        let p = Path::new(&cleaned);
        if p.components().any(|c| !matches!(c, Component::Normal(_))) {
            return None;
        }
        out.push(cleaned);
        any = true;
    }
    any.then_some(out)
}

/// 移除 Windows 不允許的字元。
fn sanitize_component(s: &str) -> String {
    if cfg!(windows) {
        let mut r: String = s
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
                c if (c as u32) < 32 => '_',
                c => c,
            })
            .collect();
        while r.ends_with(' ') || r.ends_with('.') {
            r.pop();
        }
        r
    } else {
        s.to_string()
    }
}

/// 還沒被使用的新名稱：aaa.zip → aaa_1.zip、aaa_2.zip…
fn numbered_path(p: &Path) -> PathBuf {
    let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let (stem, ext) = crate::ops::split_ext(&name);
    (1u64..)
        .map(|i| p.with_file_name(format!("{stem}_{i}{ext}")))
        .find(|c| c.symlink_metadata().is_err())
        .expect("unused file name")
}

/// 準備要寫的檔案路徑：建立上層資料夾，依覆寫設定決定要寫到哪裡；None = 略過這個檔案。
pub fn prepare_file(target: &Path, ow: Overwrite, progress: &Progress) -> ArcResult<Option<PathBuf>> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    if target.exists() {
        let how = if ow == Overwrite::Ask { progress.ask_overwrite(target)? } else { ow };
        match how {
            Overwrite::Skip | Overwrite::Ask => return Ok(None),
            Overwrite::Rename => return Ok(Some(numbered_path(target))),
            Overwrite::Overwrite => {
                if target.is_dir() {
                    return Ok(None);
                }
                // 唯讀檔先解除唯讀
                if let Ok(meta) = fs::metadata(target) {
                    let mut perm = meta.permissions();
                    if perm.readonly() {
                        #[allow(clippy::permissions_set_readonly_false)]
                        perm.set_readonly(false);
                        let _ = fs::set_permissions(target, perm);
                    }
                }
            }
        }
    }
    Ok(Some(target.to_path_buf()))
}

/// 設定檔案修改時間；`t` 為本機時間。
pub fn set_mtime(target: &Path, t: Option<NaiveDateTime>) {
    if let Some(t) = t {
        let secs = local_naive_to_utc(t).and_utc().timestamp();
        let st = if secs >= 0 {
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64)
        } else {
            std::time::UNIX_EPOCH - std::time::Duration::from_secs(secs.unsigned_abs())
        };
        if let Ok(f) = fs::File::options().write(true).open(target) {
            let _ = f.set_modified(st);
        }
    }
}

/// 以本機時區把系統時間轉為 NaiveDateTime。
pub fn system_time_to_naive(t: std::time::SystemTime) -> Option<NaiveDateTime> {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    Some(dt.naive_local())
}

/// 把本機時間（naive）轉成 UTC 的 NaiveDateTime，供 set_mtime 使用（壓縮格式多半存本機時間）。
pub fn local_naive_to_utc(t: NaiveDateTime) -> NaiveDateTime {
    use chrono::TimeZone;
    match chrono::Local.from_local_datetime(&t) {
        chrono::LocalResult::Single(d) | chrono::LocalResult::Ambiguous(d, _) => d.naive_utc(),
        chrono::LocalResult::None => t,
    }
}

// ---------------------------------------------------------------------------
// 分派
// ---------------------------------------------------------------------------

pub fn list(path: &Path, password: Option<&str>) -> ArcResult<Vec<Entry>> {
    let kind = detect_any(path).ok_or_else(|| ArcError::Unsupported(tr("無法辨識的壓縮檔格式", "Unrecognized archive format").into()))?;
    let mut entries = match kind {
        Kind::Zip => zipfmt::list(path, password)?,
        Kind::SevenZ => sevenz::list(path, password)?,
        Kind::Rar => rar::list(path, password)?,
        Kind::Iso => iso::list(path)?,
        k => tarfmt::list(path, k)?,
    };
    add_missing_dirs(&mut entries);
    Ok(entries)
}

pub struct ExtractOptions<'a> {
    pub dest: &'a Path,
    pub password: Option<&'a str>,
    pub selection: &'a Selection,
    pub overwrite: Overwrite,
}

pub fn extract(path: &Path, opts: &ExtractOptions, progress: &Progress) -> ArcResult<()> {
    let kind = detect_any(path).ok_or_else(|| ArcError::Unsupported(tr("無法辨識的壓縮檔格式", "Unrecognized archive format").into()))?;
    fs::create_dir_all(opts.dest)?;
    match kind {
        Kind::Zip => zipfmt::extract(path, opts, progress),
        Kind::SevenZ => sevenz::extract(path, opts, progress),
        Kind::Rar => rar::extract(path, opts, progress),
        Kind::Iso => iso::extract(path, opts, progress),
        k => tarfmt::extract(path, k, opts, progress),
    }
}

/// 測試壓縮檔完整性，回傳檢查過的檔案數。
pub fn test(path: &Path, password: Option<&str>, progress: &Progress) -> ArcResult<usize> {
    let kind = detect_any(path).ok_or_else(|| ArcError::Unsupported(tr("無法辨識的壓縮檔格式", "Unrecognized archive format").into()))?;
    match kind {
        Kind::Zip => zipfmt::test(path, password, progress),
        Kind::SevenZ => sevenz::test(path, password, progress),
        Kind::Rar => rar::test(path, password, progress),
        Kind::Iso => iso::test(path, progress),
        k => tarfmt::test(path, k, progress),
    }
}

/// 從壓縮檔刪除項目（資料夾會連同內容一起刪除）。
pub fn delete_entries(path: &Path, items: &[String], password: Option<&str>, progress: &Progress) -> ArcResult<()> {
    let kind = detect_any(path).ok_or_else(|| ArcError::Unsupported(tr("無法辨識的壓縮檔格式", "Unrecognized archive format").into()))?;
    let sel = Selection { items: items.to_vec(), strip_prefix: String::new() };
    match kind {
        Kind::Zip => zipfmt::delete(path, &sel, progress),
        Kind::SevenZ => sevenz::delete(path, &sel, password, progress),
        Kind::Tar | Kind::TarGz | Kind::TarBz2 | Kind::TarXz | Kind::TarZst => tarfmt::delete(path, kind, &sel, progress),
        k => Err(ArcError::Unsupported(trf!("{} 格式不支援刪除內容", "Deleting items is not supported for {} archives", k.label()))),
    }
}

/// 有些壓縮檔不會為資料夾建立項目，補上缺少的上層資料夾讓瀏覽正常。
fn add_missing_dirs(entries: &mut Vec<Entry>) {
    use std::collections::HashSet;
    let mut dirs: HashSet<String> = entries.iter().filter(|e| e.is_dir).map(|e| e.path.clone()).collect();
    let mut extra = Vec::new();
    for e in entries.iter() {
        let mut p = e.path.as_str();
        while let Some(i) = p.rfind('/') {
            p = &p[..i];
            if p.is_empty() {
                break;
            }
            if dirs.insert(p.to_string()) {
                extra.push(Entry { path: p.to_string(), is_dir: true, size: 0, modified: None, encrypted: false });
            }
        }
    }
    entries.extend(extra);
}

/// 把壓縮檔內的名稱正規化：`\` → `/`、去掉開頭 `/` 與 `./`、去掉結尾 `/`。
pub fn normalize_name(name: &str) -> String {
    let mut s = name.replace('\\', "/");
    while let Some(r) = s.strip_prefix("./") {
        s = r.to_string();
    }
    let s = s.trim_start_matches('/');
    s.trim_end_matches('/').to_string()
}

// ---------------------------------------------------------------------------
// 壓縮
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OutFormat {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
}

impl OutFormat {
    pub const ALL: [OutFormat; 7] = [
        OutFormat::Zip,
        OutFormat::SevenZ,
        OutFormat::Tar,
        OutFormat::TarGz,
        OutFormat::TarBz2,
        OutFormat::TarXz,
        OutFormat::TarZst,
    ];
    pub fn ext(self) -> &'static str {
        match self {
            OutFormat::Zip => "zip",
            OutFormat::SevenZ => "7z",
            OutFormat::Tar => "tar",
            OutFormat::TarGz => "tar.gz",
            OutFormat::TarBz2 => "tar.bz2",
            OutFormat::TarXz => "tar.xz",
            OutFormat::TarZst => "tar.zst",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            OutFormat::Zip => "zip",
            OutFormat::SevenZ => "7z",
            OutFormat::Tar => "tar",
            OutFormat::TarGz => "tar.gz",
            OutFormat::TarBz2 => "tar.bz2",
            OutFormat::TarXz => "tar.xz",
            OutFormat::TarZst => "tar.zst",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Level {
    Store,
    Fastest,
    Fast,
    Normal,
    Good,
    Best,
}

impl Level {
    pub const ALL: [Level; 6] = [Level::Store, Level::Fastest, Level::Fast, Level::Normal, Level::Good, Level::Best];
    pub fn label(self) -> &'static str {
        match self {
            Level::Store => tr("僅儲存", "Store"),
            Level::Fastest => tr("最快", "Fastest"),
            Level::Fast => tr("快", "Fast"),
            Level::Normal => tr("一般", "Normal"),
            Level::Good => tr("佳", "Good"),
            Level::Best => tr("最佳", "Best"),
        }
    }
    /// 0–9 的通用等級（僅儲存 = 0）。
    pub fn n(self) -> u32 {
        match self {
            Level::Store => 0,
            Level::Fastest => 1,
            Level::Fast => 3,
            Level::Normal => 5,
            Level::Good => 7,
            Level::Best => 9,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompressOptions {
    pub format: OutFormat,
    pub level: Level,
    /// 只有 7z 使用
    pub password: Option<String>,
    /// 只有 7z 使用：分割大小（位元組）
    pub split_size: Option<u64>,
}

/// 要放進壓縮檔的一個來源項目。
pub struct SourceItem {
    pub abs: PathBuf,
    /// 壓縮檔內的名稱（`/` 分隔）
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<std::time::SystemTime>,
}

/// 展開來源（資料夾遞迴），名稱以各來源的上層資料夾為基準。
pub fn collect_sources(sources: &[PathBuf], exclude: Option<&Path>) -> ArcResult<Vec<SourceItem>> {
    let mut out = Vec::new();
    for src in sources {
        let base = src.parent().map(Path::to_path_buf).unwrap_or_default();
        for entry in walkdir::WalkDir::new(src).follow_links(false).sort_by_file_name() {
            let entry = entry?;
            let abs = entry.path().to_path_buf();
            if let Some(ex) = exclude
                && same_path(&abs, ex)
            {
                continue;
            }
            let meta = entry.metadata()?;
            if meta.file_type().is_symlink() {
                continue;
            }
            let rel = abs.strip_prefix(&base).unwrap_or(&abs);
            let name = rel
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
            if name.is_empty() {
                continue;
            }
            out.push(SourceItem {
                abs,
                name,
                is_dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
                modified: meta.modified().ok(),
            });
        }
    }
    Ok(out)
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

pub fn compress(sources: &[PathBuf], dest: &Path, opts: &CompressOptions, progress: &Progress) -> ArcResult<()> {
    let items = collect_sources(sources, Some(dest))?;
    progress.total.store(items.iter().map(|i| i.size).sum(), Ordering::Relaxed);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    // 先寫到暫存檔，成功後再改名，避免失敗時留下壞檔。
    let tmp = dest.with_file_name(format!(
        "{}.awayzip-tmp",
        dest.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    ));
    let result = match opts.format {
        OutFormat::Zip => zipfmt::compress(&items, &tmp, opts.level, progress),
        OutFormat::SevenZ => sevenz::compress(&items, &tmp, opts.level, opts.password.as_deref(), progress),
        f => tarfmt::compress(&items, &tmp, f, opts.level, progress),
    };
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    match opts.split_size.filter(|_| opts.format == OutFormat::SevenZ) {
        Some(size) if size > 0 => {
            let r = multivol::split_file(&tmp, dest, size, progress);
            let _ = fs::remove_file(&tmp);
            r
        }
        _ => {
            if dest.exists() {
                fs::remove_file(dest)?;
            }
            fs::rename(&tmp, dest)?;
            Ok(())
        }
    }
}

/// 把壓縮檔重寫到暫存檔後取代原檔（刪除項目用）。
pub fn replace_with(original: &Path, tmp: &Path) -> ArcResult<()> {
    let backup = original.with_extension("awayzip-bak");
    fs::rename(original, &backup)?;
    if let Err(e) = fs::rename(tmp, original) {
        let _ = fs::rename(&backup, original);
        return Err(e.into());
    }
    let _ = fs::remove_file(&backup);
    Ok(())
}

pub fn tmp_path_for(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.awayzip-tmp",
        path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 依序回答同名檔案的問題，回傳被問到的檔名。
    fn extract_answering(arc: &Path, dest: &Path, answers: &[(Overwrite, bool)]) -> (ArcResult<()>, Vec<String>) {
        let progress = Progress::default();
        let finished = AtomicBool::new(false);
        std::thread::scope(|s| {
            let ui = s.spawn(|| {
                let mut asked = vec![];
                while !finished.load(Ordering::Relaxed) {
                    if let Some(c) = progress.conflict() {
                        match answers.get(asked.len()) {
                            Some((how, rest)) => progress.answer(*how, *rest),
                            None => progress.cancel.store(true, Ordering::Relaxed),
                        }
                        asked.push(crate::ops::file_name(&c.target));
                        if progress.is_cancelled() {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                asked
            });
            let opts = ExtractOptions { dest, password: None, selection: &Selection::all(), overwrite: Overwrite::Ask };
            let r = extract(arc, &opts, &progress);
            finished.store(true, Ordering::Relaxed);
            (r, ui.join().unwrap())
        })
    }

    #[test]
    fn asks_before_overwriting() {
        let root = std::env::temp_dir().join(format!("awayzip-ask-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let names = ["a.txt", "b.txt", "c.tar.gz", "d.txt"];
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        for n in names {
            fs::write(src.join(n), "new").unwrap();
        }
        let sources: Vec<PathBuf> = names.iter().map(|n| src.join(n)).collect();
        for format in [OutFormat::Zip, OutFormat::SevenZ, OutFormat::Tar, OutFormat::TarGz] {
            let arc = root.join(format!("t.{}", format.ext()));
            let opts = CompressOptions { format, level: Level::Normal, password: None, split_size: None };
            compress(&sources, &arc, &opts, &Progress::default()).unwrap();
            let dest = root.join("out");
            let reset = || {
                let _ = fs::remove_dir_all(&dest);
                fs::create_dir_all(&dest).unwrap();
                for n in names {
                    fs::write(dest.join(n), "old").unwrap();
                }
            };
            let read = |n: &str| fs::read_to_string(dest.join(n)).unwrap_or_default();

            // 沒有同名檔案時不詢問
            let _ = fs::remove_dir_all(&dest);
            let (r, asked) = extract_answering(&arc, &dest, &[]);
            assert!(r.is_ok() && asked.is_empty());

            // 覆寫、略過、新名稱、後續都新名稱
            reset();
            fs::write(dest.join("d_1.txt"), "old").unwrap();
            use Overwrite::{Overwrite as O, Rename as R, Skip as S};
            let (r, asked) = extract_answering(&arc, &dest, &[(O, false), (S, false), (R, true)]);
            assert!(r.is_ok());
            assert_eq!(asked, names[..3]);
            assert_eq!((read("a.txt"), read("b.txt")), ("new".into(), "old".into()));
            assert_eq!((read("c.tar.gz"), read("c_1.tar.gz")), ("old".into(), "new".into()));
            assert_eq!((read("d.txt"), read("d_1.txt"), read("d_2.txt")), ("old".into(), "old".into(), "new".into()));

            // 後續都覆寫／都略過：只問一次
            for (how, text) in [(O, "new"), (S, "old")] {
                reset();
                let (r, asked) = extract_answering(&arc, &dest, &[(how, true)]);
                assert!(r.is_ok());
                assert_eq!(asked.len(), 1);
                assert!(names.iter().all(|n| read(n) == text));
            }

            // 詢問時取消：原檔不變
            reset();
            let (r, _) = extract_answering(&arc, &dest, &[]);
            assert!(matches!(r, Err(ArcError::Cancelled)));
            assert!(names.iter().all(|n| read(n) == "old"));
        }
        let _ = fs::remove_dir_all(&root);
    }
}
