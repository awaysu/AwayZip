//! 背景執行的工作（列出、解壓縮、測試、壓縮、刪除）。

use crate::i18n::tr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui;

use crate::archive::{self, ArcError, ArcResult, CompressOptions, Entry, Overwrite, Progress, Selection};

#[derive(Clone, Debug)]
pub enum Op {
    List { path: PathBuf },
    /// (壓縮檔, 目的資料夾)
    Extract { jobs: Vec<(PathBuf, PathBuf)>, selection: Selection, overwrite: Overwrite },
    Test { archives: Vec<PathBuf> },
    Compress { sources: Vec<PathBuf>, dest: PathBuf, opts: CompressOptions },
    DeleteEntries { archive: PathBuf, items: Vec<String> },
    DeleteFiles { paths: Vec<PathBuf> },
    OpenEntry { archive: PathBuf, entry: String },
}

impl Op {
    pub fn title(&self) -> String {
        match self {
            Op::List { .. } => tr("讀取壓縮檔", "Reading archive").into(),
            Op::Extract { .. } => tr("解壓縮", "Extracting").into(),
            Op::Test { .. } => tr("測試壓縮檔", "Test archive").into(),
            Op::Compress { dest, .. } => trf!("壓縮成 {}", "Compressing to {}", file_name(dest)),
            Op::DeleteEntries { .. } => tr("從壓縮檔刪除", "Delete from archive").into(),
            Op::DeleteFiles { .. } => tr("刪除", "Delete").into(),
            Op::OpenEntry { .. } => tr("開啟檔案", "Opening file").into(),
        }
    }

    /// 主要操作的壓縮檔（用來記住密碼）。
    pub fn archive(&self) -> Option<&Path> {
        match self {
            Op::List { path } => Some(path),
            Op::Extract { jobs, .. } => jobs.first().map(|j| j.0.as_path()),
            Op::Test { archives } => archives.first().map(PathBuf::as_path),
            Op::DeleteEntries { archive, .. } | Op::OpenEntry { archive, .. } => Some(archive),
            _ => None,
        }
    }
}

pub enum OpOutput {
    Listed(PathBuf, Vec<Entry>),
    Extracted(PathBuf),
    Tested(String),
    Compressed(PathBuf),
    Done,
}

pub struct Task {
    pub op: Op,
    pub password: Option<String>,
    pub progress: Arc<Progress>,
    pub result: Arc<Mutex<Option<ArcResult<OpOutput>>>>,
    pub started: Instant,
}

impl Task {
    pub fn start(ctx: &egui::Context, op: Op, password: Option<String>) -> Self {
        let progress = Arc::new(Progress::default());
        let result = Arc::new(Mutex::new(None));
        let (p, r, o, pw, c) = (progress.clone(), result.clone(), op.clone(), password.clone(), ctx.clone());
        std::thread::spawn(move || {
            let out = run(&o, pw.as_deref(), &p);
            if let Ok(mut g) = r.lock() {
                *g = Some(out);
            }
            c.request_repaint();
        });
        Self { op, password, progress, result, started: Instant::now() }
    }

    pub fn take_result(&self) -> Option<ArcResult<OpOutput>> {
        self.result.lock().ok()?.take()
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

fn run(op: &Op, pw: Option<&str>, progress: &Progress) -> ArcResult<OpOutput> {
    match op {
        Op::List { path } => Ok(OpOutput::Listed(path.clone(), archive::list(path, pw)?)),
        Op::Extract { jobs, selection, overwrite } => {
            for (a, dest) in jobs {
                progress.done.store(0, std::sync::atomic::Ordering::Relaxed);
                archive::extract(
                    a,
                    &archive::ExtractOptions { dest, password: pw, selection, overwrite: *overwrite },
                    progress,
                )?;
            }
            Ok(OpOutput::Extracted(jobs.first().map(|j| j.1.clone()).unwrap_or_default()))
        }
        Op::Test { archives } => {
            let mut report = String::new();
            for a in archives {
                progress.done.store(0, std::sync::atomic::Ordering::Relaxed);
                let n = archive::test(a, pw, progress)?;
                report.push_str(&trf!("{}：沒有錯誤（{n} 個檔案）\n", "{}: no errors ({n} files)\n", file_name(a)));
            }
            Ok(OpOutput::Tested(report.trim_end().to_string()))
        }
        Op::Compress { sources, dest, opts } => {
            archive::compress(sources, dest, opts, progress)?;
            Ok(OpOutput::Compressed(dest.clone()))
        }
        Op::DeleteEntries { archive: a, items } => {
            archive::delete_entries(a, items, pw, progress)?;
            Ok(OpOutput::Done)
        }
        Op::DeleteFiles { paths } => {
            progress.set_current(tr("移到資源回收筒…", "Moving to Recycle Bin…"));
            trash::delete_all(paths).map_err(|e| ArcError::Other(trf!("刪除失敗：{e}", "Delete failed: {e}")))?;
            Ok(OpOutput::Done)
        }
        Op::OpenEntry { archive: a, entry } => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join("AwayZip").join(stamp.to_string());
            let parent = entry.rfind('/').map(|i| entry[..=i].to_string()).unwrap_or_default();
            let sel = Selection { items: vec![entry.clone()], strip_prefix: parent.clone() };
            archive::extract(
                a,
                &archive::ExtractOptions { dest: &dir, password: pw, selection: &sel, overwrite: Overwrite::Overwrite },
                progress,
            )?;
            let file = archive::safe_join(&dir, &entry[parent.len()..]).unwrap_or(dir);
            open::that_detached(&file).map_err(|e| ArcError::Other(trf!("無法開啟：{e}", "Cannot open: {e}")))?;
            Ok(OpOutput::Done)
        }
    }
}

/// 若檔案已存在，加上「 (2)」等編號。
pub fn unique_path(p: PathBuf) -> PathBuf {
    if !p.exists() {
        return p;
    }
    let name = file_name(&p);
    let (stem, ext) = split_ext(&name);
    let parent = p.parent().map(Path::to_path_buf).unwrap_or_default();
    for i in 2.. {
        let c = parent.join(format!("{stem} ({i}){ext}"));
        if !c.exists() {
            return c;
        }
    }
    unreachable!()
}

/// 分開主檔名與副檔名（.tar.gz 之類視為一個副檔名）。
pub fn split_ext(name: &str) -> (String, String) {
    let lower = name.to_lowercase();
    for e in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".7z.001"] {
        if lower.ends_with(e) && name.len() > e.len() {
            let i = name.len() - e.len();
            return (name[..i].to_string(), name[i..].to_string());
        }
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

/// 「壓縮成 {名稱}.zip」的名稱：單一項目用它的名稱，多個項目用上層資料夾名稱。
/// 一般檔案去掉副檔名（aaa.csv → aaa）；本身就是壓縮檔時保留完整檔名（aaa.csv.zip → aaa.csv.zip），
/// 否則會和原本的壓縮檔同名。
pub fn default_archive_name(sources: &[PathBuf]) -> String {
    match sources {
        [one] => {
            let n = file_name(one);
            if one.is_dir() || crate::archive::detect_by_name(&n).is_some() { n } else { split_ext(&n).0 }
        }
        [first, ..] => first
            .parent()
            .map(|p| file_name(p))
            .filter(|s| !s.is_empty() && !s.ends_with(':') && !s.ends_with('\\') && s != "/")
            .unwrap_or_else(|| tr("壓縮檔", "Archive").into()),
        [] => tr("壓縮檔", "Archive").into(),
    }
}
