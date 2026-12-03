//! 主視窗：左邊檔案總管、右邊壓縮檔內容、上方工作列。

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};

use crate::archive::{self, ArcError, Entry, Kind, Level, OutFormat, Selection};
use crate::cli::Launch;
use crate::config::Config;
use crate::dialogs::{CompressDlg, DlgResult, ExtractDlg, FindAction, FindDlg};
use crate::ops::{self, Op, OpOutput, Task};
use crate::{fonts, platform, shell_integration};

pub fn run(launch: Launch) -> eframe::Result<()> {
    let (title, size): (&str, [f32; 2]) = match &launch {
        Launch::Main(_) => ("AwayZip", [1200.0, 720.0]),
        Launch::Compress(_) => ("AwayZip - 壓縮成檔案", [560.0, 400.0]),
        Launch::Extract(_) => ("AwayZip - 解壓縮到", [660.0, 540.0]),
        _ => ("AwayZip", [480.0, 200.0]),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size)
            .with_min_inner_size([420.0, 180.0])
            .with_icon(app_icon())
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "AwayZip",
        options,
        Box::new(move |cc| {
            fonts::setup(&cc.egui_ctx);
            cc.egui_ctx.global_style_mut(|s| {
                s.interaction.selectable_labels = false;
                s.spacing.item_spacing = egui::vec2(8.0, 5.0);
            });
            Ok(Box::new(App::new(&cc.egui_ctx, launch)))
        }),
    )
}

/// 程式圖示（程式產生，不需要圖檔）。
fn app_icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let i = (y * n + x) * 4;
            let inside = x >= 6 && x < 58 && y >= 4 && y < 60;
            if !inside {
                continue;
            }
            let (mut r, mut g, mut b) = (245u8, 166u8, 35u8);
            // 拉鍊
            if (29..35).contains(&x) && y < 40 {
                let tooth = (y / 4) % 2 == 0;
                if tooth { (r, g, b) = (90, 60, 20) } else { (r, g, b) = (250, 220, 150) }
            }
            if (26..38).contains(&x) && (40..50).contains(&y) {
                (r, g, b) = (70, 70, 80);
            }
            rgba[i..i + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}

/// 主視窗用對話框（Modal）；從右鍵選單啟動的獨立視窗則直接佔滿整個視窗。
fn present(
    standalone: bool,
    ctx: &egui::Context,
    root: &mut egui::Ui,
    drawn: &mut bool,
    id: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    if standalone {
        if !*drawn {
            *drawn = true;
            egui::CentralPanel::default_margins().show(root, add);
        }
    } else {
        egui::Modal::new(egui::Id::unique(id)).show(ctx, add);
    }
}

// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortCol {
    Name,
    Size,
    Type,
    Modified,
}

#[derive(Clone, Copy)]
struct Sort {
    col: SortCol,
    asc: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self { col: SortCol::Name, asc: true }
    }
}

/// 表格的一列（左右兩邊共用）。
#[derive(Clone)]
struct Row {
    name: String,
    is_dir: bool,
    is_parent: bool,
    size: Option<u64>,
    type_name: String,
    modified: Option<NaiveDateTime>,
    icon: &'static str,
    /// 左邊：完整路徑；右邊：壓縮檔內路徑
    key: String,
}

fn sort_rows(rows: &mut [Row], sort: Sort) {
    rows.sort_by(|a, b| {
        use std::cmp::Ordering;
        let parent = b.is_parent.cmp(&a.is_parent);
        if parent != Ordering::Equal {
            return parent;
        }
        let dirs = b.is_dir.cmp(&a.is_dir);
        if dirs != Ordering::Equal {
            return dirs;
        }
        let o = match sort.col {
            SortCol::Name => natural_cmp(&a.name, &b.name),
            SortCol::Size => a.size.cmp(&b.size),
            SortCol::Type => a.type_name.cmp(&b.type_name).then_with(|| natural_cmp(&a.name, &b.name)),
            SortCol::Modified => a.modified.cmp(&b.modified),
        };
        if sort.asc { o } else { o.reverse() }
    });
}

/// 自然排序（file2 排在 file10 前面），不分大小寫。
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    bi.next();
                }
                let o = na.trim_start_matches('0').len().cmp(&nb.trim_start_matches('0').len()).then(
                    na.trim_start_matches('0').cmp(nb.trim_start_matches('0')),
                );
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

#[derive(Default)]
struct TableEvents {
    clicked: Option<(usize, egui::Modifiers)>,
    double: Option<usize>,
    interacted: bool,
}

fn file_table(ui: &mut egui::Ui, id: &str, rows: &[Row], sel: &BTreeSet<usize>, sort: &mut Sort, scroll_to: Option<usize>) -> (TableEvents, bool) {
    let mut ev = TableEvents::default();
    let mut sort_changed = false;
    let mods = ui.input(|i| i.modifiers);
    let mut tb = TableBuilder::new(ui)
        .id_salt(id)
        .striped(true)
        .resizable(true)
        .sense(egui::Sense::click())
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(250.0).at_least(80.0).clip(true))
        .column(Column::initial(85.0).at_least(50.0))
        .column(Column::initial(120.0).at_least(50.0).clip(true))
        .column(Column::remainder().at_least(110.0))
        .min_scrolled_height(0.0);
    if let Some(i) = scroll_to {
        tb = tb.scroll_to_row(i, Some(egui::Align::Center));
    }
    tb.header(22.0, |mut h| {
        for (label, col) in [("名稱", SortCol::Name), ("大小", SortCol::Size), ("類型", SortCol::Type), ("修改日期", SortCol::Modified)] {
            h.col(|ui| {
                let arrow = if sort.col == col { if sort.asc { " ▲" } else { " ▼" } } else { "" };
                if ui.add(egui::Button::new(RichText::new(format!("{label}{arrow}")).strong()).frame(false)).clicked() {
                    if sort.col == col {
                        sort.asc = !sort.asc;
                    } else {
                        *sort = Sort { col, asc: true };
                    }
                    sort_changed = true;
                }
            });
        }
    })
    .body(|body| {
        body.rows(21.0, rows.len(), |mut row| {
            let i = row.index();
            let r = &rows[i];
            row.set_selected(sel.contains(&i));
            row.col(|ui| {
                ui.add(egui::Label::new(format!("{} {}", r.icon, r.name)).selectable(false).truncate());
            });
            row.col(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(s) = r.size {
                        ui.add(egui::Label::new(platform::format_size(s)).selectable(false));
                    }
                });
            });
            row.col(|ui| {
                ui.add(egui::Label::new(&r.type_name).selectable(false).truncate());
            });
            row.col(|ui| {
                ui.add(egui::Label::new(platform::format_time(r.modified)).selectable(false));
            });
            let resp = row.response();
            if resp.double_clicked() {
                ev.double = Some(i);
                ev.interacted = true;
            } else if resp.clicked() {
                ev.clicked = Some((i, mods));
                ev.interacted = true;
            }
        });
    });
    (ev, sort_changed)
}

fn apply_click(sel: &mut BTreeSet<usize>, anchor: &mut Option<usize>, i: usize, m: egui::Modifiers) {
    if m.shift {
        let a = anchor.unwrap_or(i);
        sel.clear();
        sel.extend(a.min(i)..=a.max(i));
    } else if m.command {
        if !sel.remove(&i) {
            sel.insert(i);
        }
        *anchor = Some(i);
    } else {
        sel.clear();
        sel.insert(i);
        *anchor = Some(i);
    }
}

// ---------------------------------------------------------------------------

struct ArchiveView {
    path: PathBuf,
    kind: Kind,
    entries: Vec<Entry>,
    /// 資料夾 → 其下項目的索引
    children: HashMap<String, Vec<usize>>,
    dir_sizes: HashMap<String, u64>,
    /// 目前所在的資料夾（"" = 根）
    cur: String,
    rows: Vec<Row>,
    sel: BTreeSet<usize>,
    anchor: Option<usize>,
    sort: Sort,
    scroll_to: Option<usize>,
}

impl ArchiveView {
    fn new(path: PathBuf, entries: Vec<Entry>) -> Self {
        let kind = archive::detect_any(&path).unwrap_or(Kind::Zip);
        let mut children: HashMap<String, Vec<usize>> = HashMap::new();
        let mut dir_sizes: HashMap<String, u64> = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for (i, e) in entries.iter().enumerate() {
            if !seen.insert((e.path.clone(), e.is_dir)) {
                continue; // 重複的項目只顯示一次
            }
            let parent = e.path.rfind('/').map(|j| e.path[..j].to_string()).unwrap_or_default();
            children.entry(parent).or_default().push(i);
            if !e.is_dir {
                let mut p = e.path.as_str();
                while let Some(j) = p.rfind('/') {
                    p = &p[..j];
                    *dir_sizes.entry(p.to_string()).or_default() += e.size;
                }
            }
        }
        let mut v = Self {
            path,
            kind,
            entries,
            children,
            dir_sizes,
            cur: String::new(),
            rows: vec![],
            sel: BTreeSet::new(),
            anchor: None,
            sort: Sort::default(),
            scroll_to: None,
        };
        v.rebuild();
        v
    }

    fn rebuild(&mut self) {
        let mut rows = Vec::new();
        if !self.cur.is_empty() {
            rows.push(Row {
                name: "..".into(),
                is_dir: true,
                is_parent: true,
                size: None,
                type_name: String::new(),
                modified: None,
                icon: "⬆",
                key: String::new(),
            });
        }
        if let Some(idx) = self.children.get(&self.cur) {
            for &i in idx {
                let e = &self.entries[i];
                let name = e.path.rsplit('/').next().unwrap_or(&e.path).to_string();
                rows.push(Row {
                    type_name: platform::type_name(&name, e.is_dir),
                    icon: if e.is_dir { "📁" } else if e.encrypted { "🔒" } else { "📄" },
                    name,
                    is_dir: e.is_dir,
                    is_parent: false,
                    size: Some(if e.is_dir { self.dir_sizes.get(&e.path).copied().unwrap_or(0) } else { e.size }),
                    modified: e.modified,
                    key: e.path.clone(),
                });
            }
        }
        sort_rows(&mut rows, self.sort);
        self.rows = rows;
        self.sel.clear();
        self.anchor = None;
    }

    fn enter(&mut self, dir: String) {
        let prev = std::mem::replace(&mut self.cur, dir);
        self.rebuild();
        // 回上一層時，選取剛剛離開的資料夾
        if let Some(i) = self.rows.iter().position(|r| r.key == prev) {
            self.sel.insert(i);
            self.anchor = Some(i);
            self.scroll_to = Some(i);
        }
    }

    fn up(&mut self) {
        if self.cur.is_empty() {
            return;
        }
        let parent = self.cur.rfind('/').map(|j| self.cur[..j].to_string()).unwrap_or_default();
        self.enter(parent);
    }

    fn selected_keys(&self) -> Vec<String> {
        self.sel.iter().filter_map(|&i| self.rows.get(i)).filter(|r| !r.is_parent).map(|r| r.key.clone()).collect()
    }

    fn reveal(&mut self, entry: &str) {
        let parent = entry.rfind('/').map(|j| entry[..j].to_string()).unwrap_or_default();
        self.cur = parent;
        self.rebuild();
        if let Some(i) = self.rows.iter().position(|r| r.key == entry) {
            self.sel.insert(i);
            self.anchor = Some(i);
            self.scroll_to = Some(i);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Left,
    Right,
}

struct Message {
    title: String,
    body: String,
    error: bool,
    open_folder: Option<PathBuf>,
}

struct PasswordPrompt {
    op: Op,
    text: String,
    wrong: bool,
    show: bool,
}

enum Confirm {
    DeleteFiles(Vec<PathBuf>),
    DeleteEntries(PathBuf, Vec<String>),
}

pub struct App {
    ctx: egui::Context,
    cfg: Config,
    standalone: bool,

    // 左邊
    cur_dir: PathBuf,
    path_text: String,
    rows: Vec<Row>,
    sel: BTreeSet<usize>,
    anchor: Option<usize>,
    sort: Sort,
    left_error: Option<String>,
    left_scroll_to: Option<usize>,

    // 右邊
    archive: Option<ArchiveView>,
    focus: Pane,

    // 對話框與工作
    pending_click: Option<(PathBuf, Instant)>,
    ask_show: Option<PathBuf>,
    ask_dont_ask: bool,
    compress_dlg: Option<CompressDlg>,
    extract_dlg: Option<ExtractDlg>,
    find_dlg: Option<FindDlg>,
    about_open: bool,
    about_status: Option<String>,
    confirm: Option<Confirm>,
    password: Option<PasswordPrompt>,
    message: Option<Message>,
    task: Option<Task>,
    passwords: HashMap<PathBuf, String>,
    restore_archive_dir: Option<String>,
}

impl App {
    fn new(ctx: &egui::Context, launch: Launch) -> Self {
        let cfg = Config::load();
        let start_dir = cfg
            .last_dir
            .clone()
            .filter(|p| p.is_dir())
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("/"));
        let mut app = Self {
            ctx: ctx.clone(),
            cfg,
            standalone: !matches!(launch, Launch::Main(_)),
            cur_dir: PathBuf::new(),
            path_text: String::new(),
            rows: vec![],
            sel: BTreeSet::new(),
            anchor: None,
            sort: Sort::default(),
            left_error: None,
            left_scroll_to: None,
            archive: None,
            focus: Pane::Left,
            pending_click: None,
            ask_show: None,
            ask_dont_ask: false,
            compress_dlg: None,
            extract_dlg: None,
            find_dlg: None,
            about_open: false,
            about_status: None,
            confirm: None,
            password: None,
            message: None,
            task: None,
            passwords: HashMap::new(),
            restore_archive_dir: None,
        };
        match launch {
            Launch::Main(Some(p)) if p.is_dir() => app.navigate(p),
            Launch::Main(Some(p)) if p.is_file() => {
                app.navigate(p.parent().map(Path::to_path_buf).unwrap_or(start_dir));
                app.select_path(&p);
                if archive::detect_any(&p).is_some() {
                    app.open_archive(p);
                }
            }
            Launch::Main(_) => app.navigate(start_dir),
            Launch::Compress(paths) => {
                app.compress_dlg = Some(CompressDlg::new(paths, app.cfg.format, app.cfg.level));
            }
            Launch::CompressZip(paths) => {
                let dir = paths.first().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
                let dest = ops::unique_path(dir.join(format!("{}.zip", ops::default_archive_name(&paths))));
                app.start(Op::Compress {
                    sources: paths,
                    dest,
                    opts: archive::CompressOptions { format: OutFormat::Zip, level: Level::Normal, password: None, split_size: None },
                });
            }
            Launch::Extract(paths) => {
                app.extract_dlg = Some(ExtractDlg::new(paths, Selection::all()));
            }
            Launch::ExtractHere(paths) => {
                let jobs = paths
                    .into_iter()
                    .map(|a| {
                        let d = a.parent().map(Path::to_path_buf).unwrap_or_default();
                        (a, d)
                    })
                    .collect();
                app.start(Op::Extract { jobs, selection: Selection::all(), overwrite: archive::Overwrite::Overwrite });
            }
            Launch::Console(_) => {}
        }
        app
    }

    // ----- 左邊 ------------------------------------------------------------

    fn navigate(&mut self, dir: PathBuf) {
        let prev = std::mem::replace(&mut self.cur_dir, dir.clone());
        if let Err(e) = self.load_dir() {
            self.left_error = Some(format!("無法開啟 {}：{e}", dir.display()));
            self.cur_dir = prev;
            let _ = self.load_dir();
            return;
        }
        self.left_error = None;
        self.cfg.last_dir = Some(self.cur_dir.clone());
        self.cfg.save();
        // 回上一層時選取剛離開的資料夾
        if prev.parent() == Some(self.cur_dir.as_path()) {
            self.select_path(&prev);
        }
    }

    fn load_dir(&mut self) -> std::io::Result<()> {
        let rd = std::fs::read_dir(&self.cur_dir)?;
        let mut rows = Vec::new();
        if let Some(p) = self.cur_dir.parent() {
            rows.push(Row {
                name: "..".into(),
                is_dir: true,
                is_parent: true,
                size: None,
                type_name: String::new(),
                modified: None,
                icon: "⬆",
                key: p.display().to_string(),
            });
        }
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = e.metadata() else { continue };
            let is_dir = meta.is_dir();
            let is_arc = !is_dir && archive::detect_by_name(&name).is_some();
            rows.push(Row {
                type_name: platform::type_name(&name, is_dir),
                icon: if is_dir { "📁" } else if is_arc { "📦" } else { "📄" },
                is_dir,
                is_parent: false,
                size: (!is_dir).then(|| meta.len()),
                modified: meta.modified().ok().and_then(archive::system_time_to_naive),
                key: e.path().display().to_string(),
                name,
            });
        }
        sort_rows(&mut rows, self.sort);
        self.rows = rows;
        self.sel.clear();
        self.anchor = None;
        self.path_text = self.cur_dir.display().to_string();
        Ok(())
    }

    fn refresh_left(&mut self) {
        let keep: Vec<String> = self.sel.iter().filter_map(|&i| self.rows.get(i)).map(|r| r.key.clone()).collect();
        let _ = self.load_dir();
        for k in keep {
            if let Some(i) = self.rows.iter().position(|r| r.key == k) {
                self.sel.insert(i);
            }
        }
    }

    fn select_path(&mut self, p: &Path) {
        let key = p.display().to_string();
        if let Some(i) = self.rows.iter().position(|r| r.key == key) {
            self.sel.clear();
            self.sel.insert(i);
            self.anchor = Some(i);
            self.left_scroll_to = Some(i);
        }
    }

    fn left_selected(&self) -> Vec<PathBuf> {
        self.sel
            .iter()
            .filter_map(|&i| self.rows.get(i))
            .filter(|r| !r.is_parent)
            .map(|r| PathBuf::from(&r.key))
            .collect()
    }

    fn left_selected_archives(&self) -> Vec<PathBuf> {
        self.left_selected()
            .into_iter()
            .filter(|p| p.is_file() && archive::detect_by_name(&ops::file_name(p)).is_some())
            .collect()
    }

    // ----- 工作 ------------------------------------------------------------

    fn start(&mut self, op: Op) {
        let pw = op.archive().and_then(|a| self.passwords.get(a).cloned());
        self.start_with_password(op, pw);
    }

    fn start_with_password(&mut self, op: Op, pw: Option<String>) {
        self.task = Some(Task::start(&self.ctx, op, pw));
    }

    fn open_archive(&mut self, path: PathBuf) {
        self.focus = Pane::Right;
        self.start(Op::List { path });
    }

    fn finish_task(&mut self) {
        let Some(task) = &self.task else { return };
        let Some(result) = task.take_result() else { return };
        let task = self.task.take().unwrap();
        match result {
            Ok(out) => {
                if let (Some(a), Some(pw)) = (task.op.archive(), &task.password) {
                    self.passwords.insert(a.to_path_buf(), pw.clone());
                }
                if self.standalone {
                    self.close();
                    return;
                }
                match out {
                    OpOutput::Listed(path, entries) => {
                        let mut v = ArchiveView::new(path, entries);
                        if let Some(cur) = self.restore_archive_dir.take()
                            && v.children.contains_key(&cur)
                        {
                            v.cur = cur;
                            v.rebuild();
                        }
                        self.archive = Some(v);
                    }
                    OpOutput::Extracted(dest) => {
                        self.refresh_left();
                        self.message = Some(Message {
                            title: "解壓縮完成".into(),
                            body: format!("已解壓縮到：\n{}", dest.display()),
                            error: false,
                            open_folder: Some(dest),
                        });
                    }
                    OpOutput::Tested(report) => {
                        self.message = Some(Message { title: "測試完成".into(), body: report, error: false, open_folder: None });
                    }
                    OpOutput::Compressed(dest) => {
                        self.refresh_left();
                        let shown = if dest.exists() {
                            dest.clone()
                        } else {
                            PathBuf::from(format!("{}.001", dest.display()))
                        };
                        self.select_path(&shown);
                        self.message = Some(Message {
                            title: "壓縮完成".into(),
                            body: format!("已建立：\n{}", shown.display()),
                            error: false,
                            open_folder: None,
                        });
                    }
                    OpOutput::Done => {
                        match &task.op {
                            Op::DeleteEntries { archive, .. } => {
                                let cur = self.archive.as_ref().map(|a| a.cur.clone()).unwrap_or_default();
                                let p = archive.clone();
                                self.task = Some(Task::start(&self.ctx, Op::List { path: p }, task.password.clone()));
                                // 重新讀取後回到原本的資料夾
                                self.restore_archive_dir = Some(cur);
                            }
                            Op::DeleteFiles { paths } => {
                                if let Some(a) = &self.archive
                                    && paths.contains(&a.path)
                                {
                                    self.archive = None;
                                }
                                self.refresh_left();
                            }
                            _ => {}
                        }
                    }
                }
            }
            Err(ArcError::Password { wrong }) => {
                self.password = Some(PasswordPrompt { op: task.op, text: String::new(), wrong, show: false });
            }
            Err(ArcError::Cancelled) => {
                if self.standalone {
                    self.close();
                }
                self.refresh_left();
            }
            Err(e) => {
                self.refresh_left();
                self.message = Some(Message {
                    title: format!("{}失敗", task.op.title()),
                    body: e.to_string(),
                    error: true,
                    open_folder: None,
                });
            }
        }
    }

    fn close(&self) {
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    // ----- 工作列動作 ------------------------------------------------------

    fn action_compress(&mut self) {
        let src = self.left_selected();
        if src.is_empty() {
            self.info("壓縮成檔案", "請先在左邊選擇要壓縮的檔案或資料夾。");
            return;
        }
        self.compress_dlg = Some(CompressDlg::new(src, self.cfg.format, self.cfg.level));
    }

    /// 要解壓縮或測試的對象：右邊有開啟的壓縮檔且焦點在右邊，就用它；否則用左邊選取的壓縮檔。
    fn targets(&self, for_extract: bool) -> Option<(Vec<PathBuf>, Selection)> {
        if let Some(a) = &self.archive
            && (self.focus == Pane::Right || self.left_selected_archives().is_empty())
        {
            let items = if for_extract { a.selected_keys() } else { vec![] };
            let prefix = if items.is_empty() || a.cur.is_empty() { String::new() } else { format!("{}/", a.cur) };
            return Some((vec![a.path.clone()], Selection { items, strip_prefix: prefix }));
        }
        let arcs = self.left_selected_archives();
        (!arcs.is_empty()).then(|| (arcs, Selection::all()))
    }

    fn action_extract(&mut self) {
        match self.targets(true) {
            Some((arcs, sel)) => self.extract_dlg = Some(ExtractDlg::new(arcs, sel)),
            None => self.info("解壓縮到", "請先選擇壓縮檔。"),
        }
    }

    fn action_test(&mut self) {
        match self.targets(false) {
            Some((archives, _)) => self.start(Op::Test { archives }),
            None => self.info("測試", "請先選擇要測試的壓縮檔。"),
        }
    }

    fn action_delete(&mut self) {
        match self.focus {
            Pane::Right if self.archive.is_some() => {
                let a = self.archive.as_ref().unwrap();
                let items = a.selected_keys();
                if items.is_empty() {
                    self.info("刪除", "請先在右邊選擇要從壓縮檔刪除的項目。");
                } else if !a.kind.can_delete_entries() {
                    self.info("刪除", &format!("{} 格式不支援刪除壓縮檔內的項目。", a.kind.label()));
                } else {
                    self.confirm = Some(Confirm::DeleteEntries(a.path.clone(), items));
                }
            }
            _ => {
                let paths = self.left_selected();
                if paths.is_empty() {
                    self.info("刪除", "請先選擇要刪除的檔案或資料夾。");
                } else {
                    self.confirm = Some(Confirm::DeleteFiles(paths));
                }
            }
        }
    }

    fn info(&mut self, title: &str, body: &str) {
        self.message = Some(Message { title: title.into(), body: body.into(), error: false, open_folder: None });
    }

    // ----- 畫面 ------------------------------------------------------------

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let big = |icon: &str, text: &str| {
                egui::Button::new(RichText::new(format!("{icon}  {text}")).size(15.0)).min_size(egui::vec2(0.0, 34.0))
            };
            if ui.add(big("📦", "壓縮成檔案")).on_hover_text("把左邊選取的檔案或資料夾壓縮").clicked() {
                self.action_compress();
            }
            if ui.add(big("📤", "解壓縮到")).on_hover_text("選擇位置並解壓縮").clicked() {
                self.action_extract();
            }
            if ui.add(big("✔", "測試")).on_hover_text("檢查壓縮檔是否完整").clicked() {
                self.action_test();
            }
            if ui.add(big("🗑", "刪除")).on_hover_text("刪除選取的項目（Delete）").clicked() {
                self.action_delete();
            }
            if ui.add(big("🔍", "尋找")).on_hover_text("尋找檔案（Ctrl+F）").clicked() {
                self.find_dlg.get_or_insert_with(FindDlg::default);
            }
            if ui.add(big("ℹ", "關於")).clicked() {
                self.about_open = true;
                self.about_status = None;
            }
        });
    }

    fn left_pane(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("drives")
                .width(64.0)
                .selected_text(if cfg!(windows) {
                    self.cur_dir.display().to_string().chars().take(2).collect::<String>()
                } else {
                    "📁".into()
                })
                .show_ui(ui, |ui| {
                    for d in platform::drives() {
                        if ui.selectable_label(false, d.display().to_string()).clicked() {
                            self.navigate(d);
                        }
                    }
                });
            if ui.button("⬆").on_hover_text("上一層（Backspace）").clicked()
                && let Some(p) = self.cur_dir.parent()
            {
                self.navigate(p.to_path_buf());
            }
            if ui.button("⟳").on_hover_text("重新整理（F5）").clicked() {
                self.refresh_left();
            }
            let r = ui.add(egui::TextEdit::singleline(&mut self.path_text).desired_width(f32::INFINITY));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let p = PathBuf::from(self.path_text.trim());
                if p.is_file() {
                    self.navigate(p.parent().map(Path::to_path_buf).unwrap_or_default());
                    self.select_path(&p);
                } else {
                    self.navigate(p);
                }
            }
        });
        if let Some(e) = &self.left_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.separator();
        let scroll = self.left_scroll_to.take();
        let (ev, sorted) = file_table(ui, "left-table", &self.rows, &self.sel, &mut self.sort, scroll);
        if sorted {
            let keep: Vec<String> = self.sel.iter().filter_map(|&i| self.rows.get(i)).map(|r| r.key.clone()).collect();
            sort_rows(&mut self.rows, self.sort);
            self.sel = keep.iter().filter_map(|k| self.rows.iter().position(|r| &r.key == k)).collect();
        }
        if ev.interacted {
            self.focus = Pane::Left;
        }
        if let Some(i) = ev.double {
            self.pending_click = None;
            let r = self.rows[i].clone();
            let p = PathBuf::from(&r.key);
            if r.is_dir {
                self.navigate(p);
            } else if archive::detect_by_name(&r.name).is_some() {
                self.ask_show = None;
                self.open_archive(p);
            } else if let Err(e) = open::that_detached(&p) {
                self.message = Some(Message { title: "無法開啟".into(), body: e.to_string(), error: true, open_folder: None });
            }
        } else if let Some((i, m)) = ev.clicked {
            apply_click(&mut self.sel, &mut self.anchor, i, m);
            let r = &self.rows[i];
            if !m.command && !m.shift {
                if !r.is_dir && archive::detect_by_name(&r.name).is_some() {
                    let p = PathBuf::from(&r.key);
                    if self.archive.as_ref().map(|a| a.path != p).unwrap_or(true) {
                        // 等一下確認不是連按兩下，再決定要不要詢問
                        self.pending_click = Some((p, Instant::now()));
                    }
                } else {
                    self.pending_click = None;
                    self.archive = None;
                }
            }
        }
        let n = self.left_selected().len();
        let files = self.rows.iter().filter(|r| !r.is_parent).count();
        ui.label(RichText::new(format!("{files} 個項目，已選取 {n} 個")).weak().small());
    }

    fn right_pane(&mut self, ui: &mut egui::Ui) {
        let Some(a) = &mut self.archive else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("在左邊點選壓縮檔即可在這裡顯示內容").weak());
            });
            return;
        };
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(!a.cur.is_empty(), egui::Button::new("⬆")).on_hover_text("上一層").clicked() {
                a.up();
            }
            ui.label(RichText::new(format!("📦 {}", ops::file_name(&a.path))).strong());
            ui.label(RichText::new(format!("[{}]", a.kind.label())).weak());
            if !a.cur.is_empty() {
                ui.label(format!("› {}", a.cur.replace('/', " › ")));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("✖").on_hover_text("關閉壓縮檔").clicked() {
                    close = true;
                }
            });
        });
        ui.separator();
        let scroll = a.scroll_to.take();
        let (ev, sorted) = file_table(ui, "right-table", &a.rows, &a.sel, &mut a.sort, scroll);
        if sorted {
            let keep = a.selected_keys();
            sort_rows(&mut a.rows, a.sort);
            a.sel = keep.iter().filter_map(|k| a.rows.iter().position(|r| &r.key == k)).collect();
        }
        let mut open_entry = None;
        if let Some(i) = ev.double {
            let r = a.rows[i].clone();
            if r.is_parent {
                a.up();
            } else if r.is_dir {
                a.enter(r.key);
            } else {
                open_entry = Some((a.path.clone(), r.key));
            }
        } else if let Some((i, m)) = ev.clicked {
            apply_click(&mut a.sel, &mut a.anchor, i, m);
        }
        let files = a.entries.iter().filter(|e| !e.is_dir).count();
        let total: u64 = a.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        let nsel = a.selected_keys().len();
        ui.label(
            RichText::new(format!("共 {files} 個檔案，{}，已選取 {nsel} 個", platform::format_size(total)))
                .weak()
                .small(),
        );
        if ev.interacted {
            self.focus = Pane::Right;
        }
        if close {
            self.archive = None;
        }
        if let Some((archive, entry)) = open_entry {
            self.start(Op::OpenEntry { archive, entry });
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.any_modal() {
            return;
        }
        let (del, back, enter, f5, ctrl_a, ctrl_f) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::F5),
                i.modifiers.command && i.key_pressed(egui::Key::A),
                i.modifiers.command && i.key_pressed(egui::Key::F),
            )
        });
        if del {
            self.action_delete();
        }
        if ctrl_f {
            self.find_dlg.get_or_insert_with(FindDlg::default);
        }
        if f5 {
            self.refresh_left();
        }
        match self.focus {
            Pane::Right if self.archive.is_some() => {
                let a = self.archive.as_mut().unwrap();
                if back {
                    a.up();
                }
                if ctrl_a {
                    a.sel = (0..a.rows.len()).filter(|&i| !a.rows[i].is_parent).collect();
                }
                if enter && let Some(&i) = a.sel.iter().next() {
                    let r = a.rows[i].clone();
                    if r.is_parent {
                        a.up();
                    } else if r.is_dir {
                        a.enter(r.key);
                    }
                }
            }
            _ => {
                if back && let Some(p) = self.cur_dir.parent() {
                    self.navigate(p.to_path_buf());
                }
                if ctrl_a {
                    self.sel = (0..self.rows.len()).filter(|&i| !self.rows[i].is_parent).collect();
                }
                if enter && let Some(&i) = self.sel.iter().next() {
                    let r = self.rows[i].clone();
                    let p = PathBuf::from(&r.key);
                    if r.is_dir {
                        self.navigate(p);
                    } else if archive::detect_by_name(&r.name).is_some() {
                        self.open_archive(p);
                    }
                }
            }
        }
    }

    fn any_modal(&self) -> bool {
        self.ask_show.is_some()
            || self.compress_dlg.is_some()
            || self.extract_dlg.is_some()
            || self.about_open
            || self.confirm.is_some()
            || self.password.is_some()
            || self.message.is_some()
            || self.task.is_some()
    }

    fn handle_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if dropped.is_empty() || self.any_modal() {
            return;
        }
        if dropped.len() == 1 && dropped[0].is_file() && archive::detect_any(&dropped[0]).is_some() {
            let p = dropped[0].clone();
            self.navigate(p.parent().map(Path::to_path_buf).unwrap_or_default());
            self.select_path(&p);
            self.open_archive(p);
        } else {
            self.compress_dlg = Some(CompressDlg::new(dropped, self.cfg.format, self.cfg.level));
        }
    }

    // ----- 對話框 ----------------------------------------------------------

    fn dialogs(&mut self, ctx: &egui::Context, root: &mut egui::Ui) {
        let standalone = self.standalone;
        let mut drawn = false;
        // 單擊壓縮檔：超過連按兩下的時間才處理
        if let Some((p, t)) = &self.pending_click {
            let wait = Duration::from_millis(320);
            if t.elapsed() >= wait {
                let p = p.clone();
                self.pending_click = None;
                if self.cfg.auto_show_archive {
                    self.open_archive(p);
                } else {
                    self.ask_show = Some(p);
                    self.ask_dont_ask = false;
                }
            } else {
                ctx.request_repaint_after(wait - t.elapsed());
            }
        }

        if let Some(p) = self.ask_show.clone() {
            let mut answer = None;
            egui::Modal::new(egui::Id::unique("ask-show")).show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("顯示壓縮檔內容");
                ui.add_space(6.0);
                ui.label(format!("要在右邊顯示「{}」的內容嗎？", ops::file_name(&p)));
                ui.add_space(6.0);
                ui.checkbox(&mut self.ask_dont_ask, "每次都直接顯示內容，不再詢問");
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("  否  ").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        answer = Some(false);
                    }
                    if ui.button(RichText::new("  是  ").strong()).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        answer = Some(true);
                    }
                });
            });
            if let Some(yes) = answer {
                self.ask_show = None;
                if yes {
                    if self.ask_dont_ask {
                        self.cfg.auto_show_archive = true;
                        self.cfg.save();
                    }
                    self.open_archive(p);
                }
            }
        }

        if let Some(dlg) = &mut self.compress_dlg {
            let mut res = DlgResult::None;
            let show = |ui: &mut egui::Ui| {
                if !standalone {
                    ui.set_width(500.0);
                }
                ui.heading("壓縮成檔案");
                ui.add_space(4.0);
                res = dlg.ui(ui);
            };
            present(standalone, ctx, root, &mut drawn, "compress", show);
            match res {
                DlgResult::Ok(op) => {
                    self.cfg.format = dlg.format();
                    self.cfg.level = dlg.level();
                    self.cfg.save();
                    self.compress_dlg = None;
                    self.start(op);
                }
                DlgResult::Cancel => {
                    self.compress_dlg = None;
                    if self.standalone {
                        self.close();
                    }
                }
                DlgResult::None => {}
            }
        }

        if let Some(dlg) = &mut self.extract_dlg {
            let mut res = DlgResult::None;
            let show = |ui: &mut egui::Ui| {
                if !standalone {
                    ui.set_width(620.0);
                }
                ui.heading("解壓縮到");
                ui.add_space(4.0);
                res = dlg.ui(ui);
            };
            present(standalone, ctx, root, &mut drawn, "extract", show);
            match res {
                DlgResult::Ok(op) => {
                    self.extract_dlg = None;
                    self.start(op);
                }
                DlgResult::Cancel => {
                    self.extract_dlg = None;
                    if self.standalone {
                        self.close();
                    }
                }
                DlgResult::None => {}
            }
        }

        if let Some(find) = &mut self.find_dlg {
            let mut open = true;
            let mut action = FindAction::None;
            let arc = self.archive.as_ref().map(|a| (ops::file_name(&a.path), a.entries.clone()));
            let base = self.cur_dir.clone();
            egui::Window::new("🔍 尋找")
                .open(&mut open)
                .default_size([720.0, 420.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    action = find.ui(ui, &base, arc);
                });
            if !open {
                action = FindAction::Close;
            }
            match action {
                FindAction::Close => self.find_dlg = None,
                FindAction::RevealFile(p) => {
                    if let Some(parent) = p.parent() {
                        self.navigate(parent.to_path_buf());
                        self.select_path(&p);
                        self.focus = Pane::Left;
                    }
                }
                FindAction::RevealEntry(e) => {
                    if let Some(a) = &mut self.archive {
                        a.reveal(&e);
                        self.focus = Pane::Right;
                    }
                }
                FindAction::None => {}
            }
        }

        if self.about_open {
            let mut close = false;
            egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading(format!("AwayZip {}", env!("CARGO_PKG_VERSION")));
                ui.label("跨平台壓縮／解壓縮工具（Windows / macOS / Linux）");
                ui.add_space(8.0);
                egui::Grid::new("formats").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    ui.strong("壓縮與解壓縮");
                    ui.label("ZIP、7z、TAR、TAR.GZ、TAR.BZ2、TAR.XZ、TAR.ZST");
                    ui.end_row();
                    ui.strong("僅解壓縮");
                    ui.label("RAR、ISO、GZ、BZ2、XZ、ZST");
                    ui.end_row();
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "RAR 解壓縮使用 RARLAB 的 unRAR 原始碼，依其授權只能解壓縮，不能建立 RAR。\n\
                         7z 使用 sevenz-rust2（LZMA SDK 為 Public Domain），ZIP、TAR、GZ、BZ2、XZ、ZST 皆為開放格式。",
                    )
                    .small()
                    .weak(),
                );
                ui.add_space(8.0);
                ui.separator();
                ui.strong("檔案總管右鍵選單");
                let installed = shell_integration::is_installed();
                ui.label(if installed { "狀態：已安裝" } else { "狀態：未安裝" });
                ui.horizontal(|ui| {
                    if ui.button("加入右鍵選單").clicked() {
                        self.about_status = Some(shell_integration::install().unwrap_or_else(|e| format!("失敗：{e}")));
                    }
                    if ui.add_enabled(installed, egui::Button::new("移除右鍵選單")).clicked() {
                        self.about_status = Some(shell_integration::uninstall().unwrap_or_else(|e| format!("失敗：{e}")));
                    }
                });
                if let Some(s) = &self.about_status {
                    ui.label(s);
                }
                ui.add_space(6.0);
                ui.checkbox(&mut self.cfg.auto_show_archive, "點選壓縮檔時直接顯示內容，不再詢問");
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("  關閉  ").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                });
            });
            if close {
                self.about_open = false;
                self.cfg.save();
            }
        }

        if let Some(c) = &self.confirm {
            let mut answer = None;
            let (title, body) = match c {
                Confirm::DeleteFiles(p) => (
                    "刪除",
                    if p.len() == 1 {
                        format!("要把「{}」移到資源回收筒嗎？", ops::file_name(&p[0]))
                    } else {
                        format!("要把這 {} 個項目移到資源回收筒嗎？", p.len())
                    },
                ),
                Confirm::DeleteEntries(a, items) => (
                    "從壓縮檔刪除",
                    format!("要從「{}」刪除選取的 {} 個項目嗎？\n這個動作無法復原。", ops::file_name(a), items.len()),
                ),
            };
            egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading(title);
                ui.add_space(6.0);
                ui.label(body);
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("  取消  ").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        answer = Some(false);
                    }
                    if ui.button(RichText::new("  刪除  ").strong()).clicked() {
                        answer = Some(true);
                    }
                });
            });
            if let Some(yes) = answer {
                let c = self.confirm.take().unwrap();
                if yes {
                    match c {
                        Confirm::DeleteFiles(paths) => self.start(Op::DeleteFiles { paths }),
                        Confirm::DeleteEntries(archive, items) => self.start(Op::DeleteEntries { archive, items }),
                    }
                }
            }
        }

        if let Some(pp) = &mut self.password {
            let mut answer = None;
            present(standalone, ctx, root, &mut drawn, "password", |ui| {
                ui.set_width(360.0);
                ui.heading("輸入密碼");
                ui.add_space(4.0);
                if let Some(a) = pp.op.archive() {
                    ui.label(format!("「{}」已加密。", ops::file_name(a)));
                }
                if pp.wrong {
                    ui.colored_label(ui.visuals().error_fg_color, "密碼錯誤，請再試一次。");
                }
                let r = ui.add(egui::TextEdit::singleline(&mut pp.text).password(!pp.show).desired_width(f32::INFINITY));
                r.request_focus();
                ui.checkbox(&mut pp.show, "顯示密碼");
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("  取消  ").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        answer = Some(false);
                    }
                    if ui.button(RichText::new("  確定  ").strong()).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        answer = Some(true);
                    }
                });
            });
            if let Some(yes) = answer {
                let pp = self.password.take().unwrap();
                if yes {
                    self.start_with_password(pp.op, Some(pp.text));
                } else if self.standalone {
                    self.close();
                }
            }
        }

        if let Some(task) = &self.task {
            let elapsed = task.started.elapsed();
            // 讀取清單通常很快，短時間內不顯示進度視窗避免閃爍
            let quiet = matches!(task.op, Op::List { .. }) && elapsed < Duration::from_millis(400);
            if !quiet {
                let mut cancel = false;
                let p = &task.progress;
                let total = p.total.load(std::sync::atomic::Ordering::Relaxed);
                let done = p.done.load(std::sync::atomic::Ordering::Relaxed);
                let current = p.current.lock().map(|c| c.clone()).unwrap_or_default();
                let show = |ui: &mut egui::Ui| {
                    if !standalone {
                    ui.set_width(440.0);
                }
                    ui.heading(task.op.title());
                    ui.add_space(6.0);
                    let frac = if total > 0 { (done as f32 / total as f32).min(1.0) } else { 0.0 };
                    let bar = egui::ProgressBar::new(frac).show_percentage();
                    ui.add(if total > 0 { bar } else { bar.animate(true) });
                    ui.add(egui::Label::new(RichText::new(current).small()).truncate());
                    ui.label(
                        RichText::new(format!(
                            "{} / {}　已經過 {} 秒",
                            platform::format_size(done),
                            platform::format_size(total),
                            elapsed.as_secs()
                        ))
                        .small()
                        .weak(),
                    );
                    ui.add_space(4.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("  取消  ").clicked() {
                            cancel = true;
                        }
                    });
                };
                present(standalone, ctx, root, &mut drawn, "progress", show);
                if cancel {
                    task.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        if let Some(m) = &self.message {
            let mut close = false;
            let mut open_folder = false;
            let show = |ui: &mut egui::Ui| {
                if !standalone {
                    ui.set_width(400.0);
                }
                ui.heading(if m.error { format!("⚠ {}", m.title) } else { m.title.clone() });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    ui.label(&m.body);
                });
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("  確定  ").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape))
                    {
                        close = true;
                    }
                    if m.open_folder.is_some() && ui.button("開啟資料夾").clicked() {
                        open_folder = true;
                    }
                });
            };
            present(standalone, ctx, root, &mut drawn, "message", show);
            if open_folder && let Some(f) = &m.open_folder {
                let _ = open::that_detached(f);
                close = true;
            }
            if close {
                self.message = None;
                if self.standalone {
                    self.close();
                }
            }
        }
        if standalone && !drawn {
            egui::CentralPanel::default_margins().show(root, |_| {});
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.finish_task();

        if !self.standalone {
            self.handle_drop(&ctx);
            self.keyboard(&ctx);
            egui::Panel::top("toolbar").show(ui, |ui| {
                ui.add_space(4.0);
                self.toolbar(ui);
                ui.add_space(2.0);
            });
            let width = ui.available_width();
            egui::Panel::left("left")
                .resizable(true)
                .default_size(width * 0.5)
                .size_range(260.0..=width - 260.0)
                .show(ui, |ui| self.left_pane(ui));
            egui::CentralPanel::default_margins().show(ui, |ui| self.right_pane(ui));
        }
        self.dialogs(&ctx, ui);
    }
}
