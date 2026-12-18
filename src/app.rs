//! 主視窗：選單列、工作列、左邊檔案總管、右邊壓縮檔內容、狀態列。

use crate::i18n::tr;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use eframe::egui::{self, Color32, Margin, RichText, Sense, Stroke, vec2};
use egui_extras::{Column, TableBuilder};

use crate::archive::{self, ArcError, Entry, Kind, Level, OutFormat, Overwrite, Selection};
use crate::cli::Launch;
use crate::config::Config;
use crate::dialogs::{CompressDlg, DlgResult, ExtractDlg, FindAction, FindDlg, FolderBrowser};
use crate::i18n::Lang;
use crate::icons::{self, Icon};
use crate::ops::{self, Op, OpOutput, Task};
use crate::theme::{self, BAR, BORDER, CHROME, HEADER_TEXT, TEXT, TEXT_WEAK, Tool, WHITE};
use crate::{fonts, platform, shell_integration};

/// 著作權聲明（AwayZip 本身採 MIT 授權，見 LICENSE）。
/// 檢查更新的進度
enum UpdateState {
    Idle,
    Checking(std::sync::mpsc::Receiver<Option<crate::update::UpdateInfo>>),
    Done(Option<crate::update::UpdateInfo>),
}

const COPYRIGHT: &str = "Copyright © 2026 Chih-Wei Su (Awaysu)";

/// 主要的第三方元件與授權（完整清單見 THIRD-PARTY-NOTICES.txt）。
const THIRD_PARTY: &[(&str, &str)] = &[
    ("unRAR (Alexander Roshal)", "unRAR License (freeware)"),
    ("sevenz-rust2 / lzma-rust2", "Apache-2.0"),
    ("LZMA SDK (Igor Pavlov)", "Public Domain"),
    ("zip", "MIT"),
    ("flate2 / miniz_oxide / zlib-rs", "MIT / Apache-2.0 / Zlib"),
    ("bzip2 / libbz2-rs-sys", "MIT / Apache-2.0, bzip2-1.0.6"),
    ("liblzma (XZ Utils)", "MIT / Apache-2.0, 0BSD"),
    ("zstd (Meta Platforms)", "BSD-3-Clause"),
    ("tar", "MIT / Apache-2.0"),
    ("egui / eframe / egui_extras", "MIT / Apache-2.0"),
    ("ureq / rustls / ring", "MIT / Apache-2.0 / ISC"),
    ("webpki-roots", "CDLA-Permissive-2.0"),
    ("windows-rs, winreg", "MIT / Apache-2.0, MIT"),
    ("encoding_rs", "MIT / Apache-2.0, BSD-3-Clause"),
    ("chrono, serde, walkdir, trash, open, dirs", "MIT / Apache-2.0"),
];

pub fn run(launch: Launch) -> eframe::Result<()> {
    let (title, size): (&str, [f32; 2]) = match &launch {
        Launch::Main(_) => ("AwayZip", [1100.0, 620.0]),
        Launch::Compress(_) => (tr("壓縮成檔案 - AwayZip", "Add to archive - AwayZip"), [640.0, 455.0]),
        Launch::Extract(_) => (tr("解壓縮到 - AwayZip", "Extract to - AwayZip"), [560.0, 410.0]),
        _ => ("AwayZip", [520.0, 210.0]),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size)
            .with_min_inner_size([460.0, 200.0])
            // macOS 用空的圖示 ＝ 沿用 .app 裡的 icns（有 Apple 規範的留白）
            .with_icon(if cfg!(target_os = "macos") {
                egui::IconData::default()
            } else {
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/awayzip.png"))
                    .unwrap_or_else(|_| egui::IconData { rgba: icons::app_icon_rgba(64), width: 64, height: 64 })
            })
            .with_drag_and_drop(true)
            // 主視窗啟動時直接最大化；從右鍵選單開的小對話框不受影響
            .with_maximized(matches!(launch, Launch::Main(_))),
        ..Default::default()
    };
    eframe::run_native(
        "AwayZip",
        options,
        Box::new(move |cc| {
            fonts::setup(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(App::new(&cc.egui_ctx, launch)))
        }),
    )
}

/// 主視窗用對話框；從右鍵選單啟動的獨立視窗則直接佔滿整個視窗（標題在系統視窗列）。
#[allow(clippy::too_many_arguments)]
fn present(
    standalone: bool,
    ctx: &egui::Context,
    root: &mut egui::Ui,
    drawn: &mut bool,
    id: &str,
    title: &str,
    width: f32,
    add: impl FnOnce(&mut egui::Ui),
) {
    if standalone {
        if !*drawn {
            *drawn = true;
            let r = egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(CHROME).inner_margin(Margin::symmetric(16, 12)))
                .show(root, |ui| {
                    add(ui);
                    ui.min_rect().bottom()
                });
            // 內容比視窗高（字型、DPI 不同）時把視窗加高，避免底部按鈕被切掉
            let need = r.inner + 12.0;
            let have = ctx.content_rect().height();
            if need > have + 0.5 {
                let w = ctx.content_rect().width();
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w, need.ceil())));
            }
        }
    } else {
        egui::Modal::new(egui::Id::unique(id))
            .frame(
                egui::Frame::new()
                    .fill(CHROME)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(8)
                    .shadow(theme::SOFT_SHADOW),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                // 標題列
                egui::Frame::new()
                    .fill(WHITE)
                    .inner_margin(Margin::symmetric(14, 9))
                    .corner_radius(egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(title).size(14.5).color(TEXT));
                    });
                let r = ui.min_rect();
                ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, BORDER));
                egui::Frame::new().inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 14 }).show(ui, add);
            });
    }
}

// ---------------------------------------------------------------------------
// 清單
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

#[derive(Clone)]
struct Row {
    name: String,
    is_dir: bool,
    is_parent: bool,
    size: Option<u64>,
    type_name: String,
    modified: Option<NaiveDateTime>,
    icon: Icon,
    locked: bool,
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
    use std::cmp::Ordering;
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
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
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then(ta.cmp(tb));
                if o != Ordering::Equal {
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

/// 右鍵選單與功能表的動作。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Open,
    ShowArchive,
    Compress,
    CompressZip,
    ExtractTo,
    ExtractHere,
    Test,
    Delete,
    Find,
    Refresh,
    SelectAll,
    Up,
    CloseArchive,
    Settings,
    ToggleShowAll,
    GoDesktop,
    GoDownloads,
    BrowseFolder,
    About,
    CheckUpdate,
    Exit,
}

#[derive(Default)]
struct TableEvents {
    clicked: Option<(usize, egui::Modifiers)>,
    double: Option<usize>,
    right_select: Option<usize>,
    interacted: bool,
    sort_changed: bool,
    action: Option<Action>,
}

fn file_table(
    ui: &mut egui::Ui,
    id: &str,
    rows: &[Row],
    sel: &BTreeSet<usize>,
    sort: &mut Sort,
    scroll_to: Option<usize>,
    menu: &mut dyn FnMut(&mut egui::Ui) -> Option<Action>,
) -> TableEvents {
    let mut ev = TableEvents::default();
    let mods = ui.input(|i| i.modifiers);
    let mut tb = TableBuilder::new(ui)
        .id_salt(id)
        .striped(false)
        .resizable(true)
        .sense(Sense::click())
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::initial(260.0).at_least(90.0).clip(true))
        .column(Column::initial(90.0).at_least(50.0).clip(true))
        .column(Column::initial(130.0).at_least(50.0).clip(true))
        .column(Column::remainder().at_least(120.0).clip(true))
        .min_scrolled_height(0.0)
        .auto_shrink([false, false]);
    if let Some(i) = scroll_to {
        tb = tb.scroll_to_row(i, Some(egui::Align::Center));
    }
    let cols = [(tr("名稱", "Name"), SortCol::Name), (tr("大小", "Size"), SortCol::Size), (tr("類型", "Type"), SortCol::Type), (tr("修改日期", "Modified"), SortCol::Modified)];
    tb.header(24.0, |mut h| {
        for (idx, (label, col)) in cols.iter().enumerate() {
            h.col(|ui| {
                let rect = ui.max_rect().expand2(vec2(4.0, 0.0));
                let resp = ui.interact(rect, ui.scope_id().with("hdr"), Sense::click());
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(rect, 0.0, theme::HOVER);
                }
                p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, BORDER));
                if idx < 3 {
                    p.vline(rect.right() - 0.5, rect.y_range().shrink(4.0), Stroke::new(1.0, BORDER));
                }
                if idx == 1 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(4.0);
                        ui.label(RichText::new(*label).color(HEADER_TEXT));
                    });
                } else {
                    ui.label(RichText::new(*label).color(HEADER_TEXT));
                }
                if sort.col == *col {
                    let c = egui::pos2(rect.center().x, rect.top() + 4.0);
                    let pts = if sort.asc {
                        vec![c + vec2(-4.0, 3.0), c + vec2(4.0, 3.0), c + vec2(0.0, -1.0)]
                    } else {
                        vec![c + vec2(-4.0, -1.0), c + vec2(4.0, -1.0), c + vec2(0.0, 3.0)]
                    };
                    ui.painter().add(egui::Shape::convex_polygon(pts, TEXT_WEAK, Stroke::NONE));
                }
                if resp.clicked() {
                    if sort.col == *col {
                        sort.asc = !sort.asc;
                    } else {
                        *sort = Sort { col: *col, asc: true };
                    }
                    ev.sort_changed = true;
                }
            });
        }
    })
    .body(|body| {
        body.rows(22.0, rows.len(), |mut row| {
            let i = row.index();
            let r = &rows[i];
            row.set_selected(sel.contains(&i));
            row.col(|ui| {
                ui.add_space(2.0);
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons::paint(ui.painter(), rect, r.icon);
                if r.locked {
                    let small = egui::Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(9.0, 9.0));
                    icons::paint(ui.painter(), small, Icon::Lock);
                }
                ui.add(egui::Label::new(RichText::new(&r.name).color(TEXT)).selectable(false).truncate());
            });
            row.col(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(6.0);
                    if let Some(s) = r.size {
                        ui.add(egui::Label::new(RichText::new(platform::format_size(s)).color(TEXT)).selectable(false));
                    }
                });
            });
            row.col(|ui| {
                ui.add(egui::Label::new(RichText::new(&r.type_name).color(TEXT_WEAK)).selectable(false).truncate());
            });
            row.col(|ui| {
                ui.add(egui::Label::new(RichText::new(platform::format_time(r.modified)).color(TEXT_WEAK)).selectable(false));
            });
            let resp = row.response();
            if resp.double_clicked() {
                ev.double = Some(i);
                ev.interacted = true;
            } else if resp.clicked() {
                ev.clicked = Some((i, mods));
                ev.interacted = true;
            }
            if resp.secondary_clicked() {
                ev.interacted = true;
                if !sel.contains(&i) {
                    ev.right_select = Some(i);
                }
            }
            resp.context_menu(|ui| {
                ui.set_min_width(200.0);
                if let Some(a) = menu(ui) {
                    ev.action = Some(a);
                    ui.close();
                }
            });
        });
    });
    ev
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

fn menu_item(ui: &mut egui::Ui, text: &str, shortcut: &str, enabled: bool) -> bool {
    let mut b = egui::Button::new(text);
    if !shortcut.is_empty() {
        b = b.shortcut_text(RichText::new(shortcut).color(TEXT_WEAK));
    }
    ui.add_enabled(enabled, b).clicked()
}

// ---------------------------------------------------------------------------
// 壓縮檔內容
// ---------------------------------------------------------------------------

struct ArchiveView {
    path: PathBuf,
    kind: Kind,
    entries: Vec<Entry>,
    children: HashMap<String, Vec<usize>>,
    dir_sizes: HashMap<String, u64>,
    cur: String,
    rows: Vec<Row>,
    sel: BTreeSet<usize>,
    anchor: Option<usize>,
    sort: Sort,
    scroll_to: Option<usize>,
    file_size: u64,
}

impl ArchiveView {
    fn new(path: PathBuf, entries: Vec<Entry>) -> Self {
        let kind = archive::detect_any(&path).unwrap_or(Kind::Zip);
        let mut children: HashMap<String, Vec<usize>> = HashMap::new();
        let mut dir_sizes: HashMap<String, u64> = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for (i, e) in entries.iter().enumerate() {
            if !seen.insert((e.path.clone(), e.is_dir)) {
                continue;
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
        let file_size = if path.to_string_lossy().to_lowercase().ends_with(".7z.001") {
            archive::multivol::volume_paths(&path).iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum()
        } else {
            std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
        };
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
            file_size,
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
                type_name: tr("上一層", "Up one level").into(),
                modified: None,
                icon: Icon::Up,
                locked: false,
                key: String::new(),
            });
        }
        if let Some(idx) = self.children.get(&self.cur) {
            for &i in idx {
                let e = &self.entries[i];
                let name = e.path.rsplit('/').next().unwrap_or(&e.path).to_string();
                let is_arc = !e.is_dir && archive::detect_by_name(&name).is_some();
                rows.push(Row {
                    type_name: platform::type_name(&name, e.is_dir),
                    icon: if e.is_dir {
                        Icon::Folder
                    } else if is_arc {
                        Icon::Archive
                    } else {
                        Icon::File
                    },
                    locked: e.encrypted,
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
        self.cur = entry.rfind('/').map(|j| entry[..j].to_string()).unwrap_or_default();
        self.rebuild();
        if let Some(i) = self.rows.iter().position(|r| r.key == entry) {
            self.sel.insert(i);
            self.anchor = Some(i);
            self.scroll_to = Some(i);
        }
    }

    fn select_all(&mut self) {
        self.sel = (0..self.rows.len()).filter(|&i| !self.rows[i].is_parent).collect();
    }

    fn summary(&self) -> String {
        let files = self.entries.iter().filter(|e| !e.is_dir).count();
        let total: u64 = self.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        let ratio = if total > 0 && self.file_size > 0 {
            trf!("，壓縮率 {:.0}%", ", ratio {:.0}%", self.file_size as f64 * 100.0 / total as f64)
        } else {
            String::new()
        };
        trf!(
            "{} 壓縮檔，{files} 個檔案，原始大小 {}，壓縮後 {}{ratio}",
            "{} archive, {files} files, {} original, {} packed{ratio}",
            self.kind.label(),
            platform::format_size(total),
            platform::format_size(self.file_size)
        )
    }
}

// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Left,
    Right,
}

struct Message {
    title: String,
    body: String,
    icon: Icon,
    open_folder: Option<PathBuf>,
}

struct Settings {
    lang: Lang,
    auto_show: bool,
    shell_installed: bool,
    shell_status: Option<String>,
    types_registered: bool,
    types_status: Option<String>,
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

    cur_dir: PathBuf,
    path_text: String,
    rows: Vec<Row>,
    sel: BTreeSet<usize>,
    anchor: Option<usize>,
    sort: Sort,
    left_error: Option<String>,
    left_scroll_to: Option<usize>,

    archive: Option<ArchiveView>,
    focus: Pane,

    pending_click: Option<(PathBuf, Instant)>,
    ask_show: Option<PathBuf>,
    ask_dont_ask: bool,
    compress_dlg: Option<CompressDlg>,
    extract_dlg: Option<ExtractDlg>,
    find_dlg: Option<FindDlg>,
    about_open: bool,
    /// 「關於」裡的檢查更新狀態
    update: UpdateState,
    settings: Option<Settings>,
    browse_dlg: Option<FolderBrowser>,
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
            update: UpdateState::Idle,
            settings: None,
            browse_dlg: None,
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
            Launch::CompressZip(paths) => app.compress_zip(paths),
            Launch::Extract(paths) => {
                app.extract_dlg = Some(ExtractDlg::new(paths, Selection::all()));
            }
            Launch::ExtractHere(paths) => app.extract_here(paths),
            Launch::Console(_) => {}
        }
        // 只在 debug 版：啟動時直接開啟指定的視窗，方便截圖檢查
        #[cfg(debug_assertions)]
        {
            if std::env::var("AWAYZIP_DEBUG_LANG").as_deref() == Ok("en") {
                crate::i18n::set(Lang::En);
                app.refresh_left();
            }
            match std::env::var("AWAYZIP_DEBUG_OPEN").as_deref() {
                Ok("about") => app.about_open = true,
                Ok("settings") => app.do_action(Action::Settings),
                Ok("browse") => app.do_action(Action::BrowseFolder),
                _ => {}
            }
        }
        app
    }

    // ----- 左邊 ------------------------------------------------------------

    fn navigate(&mut self, dir: PathBuf) {
        let prev = std::mem::replace(&mut self.cur_dir, dir.clone());
        if let Err(e) = self.load_dir() {
            self.left_error = Some(trf!("無法開啟 {}：{e}", "Cannot open {}: {e}", dir.display()));
            self.cur_dir = prev;
            let _ = self.load_dir();
            return;
        }
        self.left_error = None;
        self.cfg.last_dir = Some(self.cur_dir.clone());
        self.cfg.save();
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
                type_name: tr("上一層", "Up one level").into(),
                modified: None,
                icon: Icon::Up,
                locked: false,
                key: p.display().to_string(),
            });
        }
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = e.metadata() else { continue };
            let is_dir = meta.is_dir();
            let is_arc = !is_dir && archive::detect_by_name(&name).is_some();
            // 預設只列出資料夾和壓縮檔
            if !is_dir && !is_arc && !self.cfg.show_all_files {
                continue;
            }
            rows.push(Row {
                type_name: platform::type_name(&name, is_dir),
                icon: if is_dir {
                    Icon::Folder
                } else if is_arc {
                    Icon::Archive
                } else {
                    Icon::File
                },
                locked: false,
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

    fn go_up(&mut self) {
        if let Some(p) = self.cur_dir.parent() {
            self.navigate(p.to_path_buf());
        }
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

    fn compress_zip(&mut self, paths: Vec<PathBuf>) {
        let dir = paths.first().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        let dest = ops::unique_path(dir.join(format!("{}.zip", ops::default_archive_name(&paths))));
        self.start(Op::Compress {
            sources: paths,
            dest,
            opts: archive::CompressOptions { format: OutFormat::Zip, level: Level::Normal, password: None, split_size: None },
        });
    }

    fn extract_here(&mut self, paths: Vec<PathBuf>) {
        let jobs = paths
            .into_iter()
            .map(|a| {
                let d = a.parent().map(Path::to_path_buf).unwrap_or_default();
                (a, d)
            })
            .collect();
        self.start(Op::Extract { jobs, selection: Selection::all(), overwrite: Overwrite::Overwrite });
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
                            title: tr("解壓縮完成", "Extraction complete").into(),
                            body: trf!("檔案已解壓縮到：\n{}", "Files were extracted to:\n{}", dest.display()),
                            icon: Icon::Info,
                            open_folder: Some(dest),
                        });
                    }
                    OpOutput::Tested(report) => {
                        self.message = Some(Message {
                            title: tr("測試完成", "Test complete").into(),
                            body: trf!("測試的壓縮檔沒有發現錯誤。\n\n{report}", "No errors were found in the tested archives.\n\n{report}"),
                            icon: Icon::Info,
                            open_folder: None,
                        });
                    }
                    OpOutput::Compressed(dest) => {
                        self.refresh_left();
                        let shown =
                            if dest.exists() { dest.clone() } else { PathBuf::from(format!("{}.001", dest.display())) };
                        self.select_path(&shown);
                        self.focus = Pane::Left;
                    }
                    OpOutput::Done => match &task.op {
                        Op::DeleteEntries { archive, .. } => {
                            let cur = self.archive.as_ref().map(|a| a.cur.clone()).unwrap_or_default();
                            let p = archive.clone();
                            self.task = Some(Task::start(&self.ctx, Op::List { path: p }, task.password.clone()));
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
                    },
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
                    title: trf!("{}失敗", "{} failed", task.op.title()),
                    body: e.to_string(),
                    icon: Icon::Error,
                    open_folder: None,
                });
            }
        }
    }

    fn close(&self) {
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    // ----- 動作 ------------------------------------------------------------

    fn info(&mut self, title: &str, body: &str) {
        self.message = Some(Message { title: title.into(), body: body.into(), icon: Icon::Info, open_folder: None });
    }

    /// 要解壓縮或測試的對象：焦點在右邊（或左邊沒選壓縮檔）時用右邊開啟的壓縮檔。
    fn targets(&self, for_extract: bool) -> Option<(Vec<PathBuf>, Selection)> {
        if let Some(a) = &self.archive
            && (self.focus == Pane::Right || self.left_selected_archives().is_empty())
        {
            let items = if for_extract && self.focus == Pane::Right { a.selected_keys() } else { vec![] };
            let prefix = if items.is_empty() || a.cur.is_empty() { String::new() } else { format!("{}/", a.cur) };
            return Some((vec![a.path.clone()], Selection { items, strip_prefix: prefix }));
        }
        let arcs = self.left_selected_archives();
        (!arcs.is_empty()).then(|| (arcs, Selection::all()))
    }

    fn can_delete(&self) -> bool {
        match self.focus {
            Pane::Right => self.archive.as_ref().is_some_and(|a| a.kind.can_delete_entries() && !a.selected_keys().is_empty()),
            Pane::Left => !self.left_selected().is_empty(),
        }
    }

    fn do_action(&mut self, a: Action) {
        match a {
            Action::Open => self.open_selected(),
            Action::ShowArchive => {
                if let Some(p) = self.left_selected_archives().into_iter().next() {
                    self.open_archive(p);
                }
            }
            Action::Compress => {
                let src = self.left_selected();
                if src.is_empty() {
                    self.info(tr("壓縮成檔案", "Add to archive"), tr("請先在左邊選擇要壓縮的檔案或資料夾。", "Select the files or folders to compress on the left first."));
                } else {
                    self.compress_dlg = Some(CompressDlg::new(src, self.cfg.format, self.cfg.level));
                }
            }
            Action::CompressZip => {
                let src = self.left_selected();
                if !src.is_empty() {
                    self.compress_zip(src);
                }
            }
            Action::ExtractTo => match self.targets(true) {
                Some((arcs, sel)) => self.extract_dlg = Some(ExtractDlg::new(arcs, sel)),
                None => self.info(tr("解壓縮到", "Extract to"), tr("請先選擇壓縮檔。", "Select an archive first.")),
            },
            Action::ExtractHere => {
                let arcs = self.left_selected_archives();
                if !arcs.is_empty() {
                    self.extract_here(arcs);
                }
            }
            Action::Test => match self.targets(false) {
                Some((archives, _)) => self.start(Op::Test { archives }),
                None => self.info(tr("測試", "Test"), tr("請先選擇要測試的壓縮檔。", "Select an archive to test first.")),
            },
            Action::Delete => self.action_delete(),
            Action::Find => {
                self.find_dlg.get_or_insert_with(FindDlg::default);
            }
            Action::Refresh => {
                self.refresh_left();
                if let Some(a) = &self.archive {
                    let cur = a.cur.clone();
                    let p = a.path.clone();
                    self.restore_archive_dir = Some(cur);
                    self.start(Op::List { path: p });
                }
            }
            Action::SelectAll => match self.focus {
                Pane::Right if self.archive.is_some() => self.archive.as_mut().unwrap().select_all(),
                _ => self.sel = (0..self.rows.len()).filter(|&i| !self.rows[i].is_parent).collect(),
            },
            Action::Up => match self.focus {
                Pane::Right if self.archive.is_some() => self.archive.as_mut().unwrap().up(),
                _ => self.go_up(),
            },
            Action::CloseArchive => {
                self.archive = None;
                self.focus = Pane::Left;
            }
            Action::Settings => {
                self.settings = Some(Settings {
                    lang: self.cfg.lang(),
                    auto_show: self.cfg.auto_show_archive,
                    shell_installed: shell_integration::is_installed(),
                    shell_status: None,
                    types_registered: shell_integration::assoc::is_registered(),
                    types_status: None,
                });
            }
            Action::ToggleShowAll => {
                self.cfg.show_all_files = !self.cfg.show_all_files;
                self.cfg.save();
                self.refresh_left();
            }
            Action::GoDesktop => {
                if let Some(d) = dirs::desktop_dir() {
                    self.navigate(d);
                }
            }
            Action::GoDownloads => {
                if let Some(d) = dirs::download_dir() {
                    self.navigate(d);
                }
            }
            Action::BrowseFolder => {
                let title = tr("選擇要在左邊顯示的資料夾：", "Choose the folder to show on the left:");
                match platform::pick_folder(title, &self.cur_dir) {
                    Ok(Some(p)) => self.navigate(p),
                    Ok(None) => {}
                    // 沒有系統對話框的平台：用程式內建的資料夾選擇器
                    Err(()) => self.browse_dlg = Some(FolderBrowser::new(self.cur_dir.clone())),
                }
            }
            Action::About => {
                self.about_open = true;
            }
            Action::CheckUpdate => {
                self.about_open = true;
                self.start_update_check();
            }
            Action::Exit => self.close(),
        }
    }

    fn open_selected(&mut self) {
        match self.focus {
            Pane::Right if self.archive.is_some() => {
                let a = self.archive.as_mut().unwrap();
                let Some(&i) = a.sel.iter().next() else { return };
                let r = a.rows[i].clone();
                if r.is_parent {
                    a.up();
                } else if r.is_dir {
                    a.enter(r.key);
                } else {
                    let p = a.path.clone();
                    self.start(Op::OpenEntry { archive: p, entry: r.key });
                }
            }
            _ => {
                let Some(&i) = self.sel.iter().next() else { return };
                let r = self.rows[i].clone();
                self.open_left_row(&r);
            }
        }
    }

    fn open_left_row(&mut self, r: &Row) {
        let p = PathBuf::from(&r.key);
        if r.is_dir {
            self.navigate(p);
        } else if archive::detect_by_name(&r.name).is_some() {
            self.ask_show = None;
            self.open_archive(p);
        } else if let Err(e) = open::that_detached(&p) {
            self.message = Some(Message { title: tr("無法開啟", "Cannot open").into(), body: e.to_string(), icon: Icon::Error, open_folder: None });
        }
    }

    fn action_delete(&mut self) {
        match self.focus {
            Pane::Right if self.archive.is_some() => {
                let a = self.archive.as_ref().unwrap();
                let items = a.selected_keys();
                if items.is_empty() {
                    self.info(tr("刪除", "Delete"), tr("請先在右邊選擇要從壓縮檔刪除的項目。", "Select the items to delete from the archive on the right first."));
                } else if !a.kind.can_delete_entries() {
                    self.info(tr("刪除", "Delete"), &trf!("{} 格式不支援刪除壓縮檔內的項目。", "Deleting items is not supported for {} archives.", a.kind.label()));
                } else {
                    self.confirm = Some(Confirm::DeleteEntries(a.path.clone(), items));
                }
            }
            _ => {
                let paths = self.left_selected();
                if paths.is_empty() {
                    self.info(tr("刪除", "Delete"), tr("請先選擇要刪除的檔案或資料夾。", "Select the files or folders to delete first."));
                } else {
                    self.confirm = Some(Confirm::DeleteFiles(paths));
                }
            }
        }
    }

    // ----- 畫面 ------------------------------------------------------------

    /// 在背景向網站查詢最新版本；結果在「關於」視窗顯示。
    fn start_update_check(&mut self) {
        if matches!(self.update, UpdateState::Checking(_)) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::update::fetch(env!("CARGO_PKG_VERSION")));
            ctx.request_repaint();
        });
        self.update = UpdateState::Checking(rx);
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let mut act = None;
        let has_archive_target = self.targets(false).is_some();
        let can_delete = self.can_delete();
        let has_left_sel = !self.left_selected().is_empty();
        let has_left_arc = !self.left_selected_archives().is_empty();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(tr("檔案(F)", "File"), |ui| {
                ui.set_min_width(220.0);
                if menu_item(ui, tr("開啟", "Open"), "Enter", true) {
                    act = Some(Action::Open);
                }
                if menu_item(ui, tr("顯示壓縮檔內容", "Show archive contents"), "", has_left_arc) {
                    act = Some(Action::ShowArchive);
                }
                if menu_item(ui, tr("關閉壓縮檔", "Close archive"), "", self.archive.is_some()) {
                    act = Some(Action::CloseArchive);
                }
                ui.separator();
                if menu_item(ui, tr("上一層", "Up one level"), "Backspace", true) {
                    act = Some(Action::Up);
                }
                if menu_item(ui, tr("重新整理", "Refresh"), "F5", true) {
                    act = Some(Action::Refresh);
                }
                if menu_item(ui, tr("全選", "Select all"), "Ctrl+A", true) {
                    act = Some(Action::SelectAll);
                }
                ui.separator();
                if menu_item(ui, tr("結束", "Exit"), "Alt+F4", true) {
                    act = Some(Action::Exit);
                }
            });
            ui.menu_button(tr("命令(C)", "Commands"), |ui| {
                ui.set_min_width(220.0);
                if menu_item(ui, tr("壓縮成檔案…", "Add to archive…"), "Alt+A", has_left_sel) {
                    act = Some(Action::Compress);
                }
                if menu_item(ui, tr("解壓縮到…", "Extract to…"), "Alt+E", has_archive_target) {
                    act = Some(Action::ExtractTo);
                }
                if menu_item(ui, tr("解壓縮到這裡", "Extract here"), "", has_left_arc) {
                    act = Some(Action::ExtractHere);
                }
                if menu_item(ui, tr("測試壓縮檔", "Test archive"), "Alt+T", has_archive_target) {
                    act = Some(Action::Test);
                }
                ui.separator();
                if menu_item(ui, tr("刪除", "Delete"), "Del", can_delete) {
                    act = Some(Action::Delete);
                }
                if menu_item(ui, tr("尋找檔案…", "Find files…"), "Ctrl+F", true) {
                    act = Some(Action::Find);
                }
            });
            ui.menu_button(tr("選項(O)", "Options"), |ui| {
                ui.set_min_width(200.0);
                let mut all = self.cfg.show_all_files;
                if ui.checkbox(&mut all, tr("顯示全部檔案", "Show all files")).clicked() {
                    act = Some(Action::ToggleShowAll);
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, tr("設定…", "Settings…"), "", true) {
                    act = Some(Action::Settings);
                }
            });
            ui.menu_button(tr("說明(H)", "Help"), |ui| {
                ui.set_min_width(180.0);
                if menu_item(ui, tr("檢查更新…", "Check for updates…"), "", true) {
                    act = Some(Action::CheckUpdate);
                }
                ui.separator();
                if menu_item(ui, tr("關於 AwayZip", "About AwayZip"), "", true) {
                    act = Some(Action::About);
                }
            });
        });
        if let Some(a) = act {
            self.do_action(a);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let has_left_sel = !self.left_selected().is_empty();
        let has_target = self.targets(false).is_some();
        let can_delete = self.can_delete();
        let mut act = None;
        // 執行中的工作對應的按鈕變紅底白字
        let running = |want: fn(&Op) -> bool| self.task.as_ref().is_some_and(|t| want(&t.op));
        let state = |enabled: bool, run: bool| if run { Tool::Running } else { Tool::enabled(enabled) };
        let st_compress = state(has_left_sel, running(|o| matches!(o, Op::Compress { .. })));
        let st_extract = state(has_target, running(|o| matches!(o, Op::Extract { .. })));
        let st_test = state(has_target, running(|o| matches!(o, Op::Test { .. })));
        let st_delete = state(can_delete, running(|o| matches!(o, Op::DeleteEntries { .. } | Op::DeleteFiles { .. })));
        let all = self.cfg.show_all_files;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if theme::tool_button(ui, Icon::Compress, tr("壓縮", "Compress"), st_compress)
                .on_hover_text(tr("壓縮成檔案：把左邊選取的檔案或資料夾壓縮成壓縮檔", "Add to archive: compress the selected files or folders"))
                .clicked()
            {
                act = Some(Action::Compress);
            }
            if theme::tool_button(ui, Icon::Extract, tr("解壓縮", "Extract"), st_extract)
                .on_hover_text(tr("解壓縮到：選擇位置並解壓縮", "Extract to: choose a destination and extract"))
                .clicked()
            {
                act = Some(Action::ExtractTo);
            }
            if theme::tool_button(ui, Icon::Test, tr("測試", "Test"), st_test).on_hover_text(tr("測試：檢查壓縮檔是否完整", "Test: check archive integrity")).clicked() {
                act = Some(Action::Test);
            }
            theme::tool_separator(ui);
            if theme::tool_button(ui, Icon::Delete, tr("刪除", "Delete"), st_delete).on_hover_text(tr("刪除選取的項目（Del）", "Delete selected items (Del)")).clicked() {
                act = Some(Action::Delete);
            }
            if theme::tool_button(ui, Icon::Find, tr("尋找", "Find"), Tool::Normal).on_hover_text(tr("尋找檔案（Ctrl+F）", "Find files (Ctrl+F)")).clicked() {
                act = Some(Action::Find);
            }
            if theme::tool_button(ui, Icon::ShowAll, tr("全部檔案", "All files"), if all { Tool::On } else { Tool::Normal })
                .on_hover_text(if all {
                    tr("顯示全部檔案（開啟中）：按一下改成只顯示資料夾和壓縮檔", "Show all files (on): click to show folders and archives only")
                } else {
                    tr("顯示全部檔案（關閉中）：目前只顯示資料夾和壓縮檔，按一下顯示全部檔案", "Show all files (off): only folders and archives are shown; click to show all files")
                })
                .clicked()
            {
                act = Some(Action::ToggleShowAll);
            }
            theme::tool_separator(ui);
            if theme::tool_button(ui, Icon::Settings, tr("設定", "Settings"), Tool::Normal)
                .on_hover_text(tr("設定：語言、壓縮檔顯示方式、右鍵選單", "Settings: language, archive display, context menu"))
                .clicked()
            {
                act = Some(Action::Settings);
            }
            if theme::tool_button(ui, Icon::Info, tr("關於", "About"), Tool::Normal).on_hover_text(tr("關於 AwayZip", "About AwayZip")).clicked() {
                act = Some(Action::About);
            }
        });
        if let Some(a) = act {
            self.do_action(a);
        }
    }

    fn left_pane(&mut self, ui: &mut egui::Ui) {
        // 位址列
        let mut act = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if theme::icon_button(ui, Icon::Up, self.cur_dir.parent().is_some()).on_hover_text(tr("上一層（Backspace）", "Up one level (Backspace)")).clicked() {
                act = Some(Action::Up);
            }
            if theme::icon_button(ui, Icon::Desktop, true).on_hover_text(tr("桌面", "Desktop")).clicked() {
                act = Some(Action::GoDesktop);
            }
            if theme::icon_button(ui, Icon::Downloads, true).on_hover_text(tr("下載", "Downloads")).clicked() {
                act = Some(Action::GoDownloads);
            }
            if theme::icon_button(ui, Icon::Refresh, true).on_hover_text(tr("重新整理（F5）", "Refresh (F5)")).clicked() {
                act = Some(Action::Refresh);
            }
            let drive = if cfg!(windows) {
                self.cur_dir.display().to_string().chars().take(2).collect::<String>()
            } else {
                "/".into()
            };
            egui::ComboBox::from_id_salt("drives").width(58.0).selected_text(drive).show_ui(ui, |ui| {
                for d in platform::drives() {
                    if ui.selectable_label(false, d.display().to_string()).clicked() {
                        self.navigate(d);
                    }
                }
            });
            // 寬度要剛好扣掉右邊「…」按鈕，否則內容比左框寬，左框每畫一次就被撐寬一點
            const BROWSE_W: f32 = 34.0;
            let gap = ui.spacing().item_spacing.x;
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.path_text)
                    .desired_width((ui.available_width() - BROWSE_W - gap).max(80.0))
                    .margin(Margin::symmetric(6, 4)),
            );
            if ui
                .add_sized(vec2(BROWSE_W, 26.0), egui::Button::new("…"))
                .on_hover_text(tr("瀏覽資料夾", "Browse for folder"))
                .clicked()
            {
                act = Some(Action::BrowseFolder);
            }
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
        if let Some(a) = act {
            self.focus = Pane::Left;
            self.do_action(a);
        }
        if let Some(e) = &self.left_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.add_space(2.0);

        let scroll = self.left_scroll_to.take();
        let sel_paths = self.left_selected();
        let n_arc = self.left_selected_archives().len();
        let all_arc = n_arc > 0 && n_arc == sel_paths.len();
        let zip_name = ops::default_archive_name(&sel_paths);
        let has_sel = !sel_paths.is_empty();
        let mut menu = |ui: &mut egui::Ui| -> Option<Action> {
            let mut a = None;
            if menu_item(ui, tr("開啟", "Open"), "Enter", true) {
                a = Some(Action::Open);
            }
            if all_arc && n_arc == 1 && menu_item(ui, tr("顯示壓縮檔內容", "Show archive contents"), "", true) {
                a = Some(Action::ShowArchive);
            }
            ui.separator();
            if menu_item(ui, tr("壓縮成檔案…", "Add to archive…"), "", has_sel) {
                a = Some(Action::Compress);
            }
            if menu_item(ui, &trf!("壓縮成 \"{zip_name}.zip\"", "Compress to \"{zip_name}.zip\""), "", has_sel) {
                a = Some(Action::CompressZip);
            }
            if all_arc {
                ui.separator();
                if menu_item(ui, tr("解壓縮到…", "Extract to…"), "", true) {
                    a = Some(Action::ExtractTo);
                }
                if menu_item(ui, tr("解壓縮到這裡", "Extract here"), "", true) {
                    a = Some(Action::ExtractHere);
                }
                if menu_item(ui, tr("測試壓縮檔", "Test archive"), "", true) {
                    a = Some(Action::Test);
                }
            }
            ui.separator();
            if menu_item(ui, tr("刪除", "Delete"), "Del", has_sel) {
                a = Some(Action::Delete);
            }
            if menu_item(ui, tr("重新整理", "Refresh"), "F5", true) {
                a = Some(Action::Refresh);
            }
            a
        };
        let ev = theme::list_frame()
            .show(ui, |ui| file_table(ui, "left-table", &self.rows, &self.sel, &mut self.sort, scroll, &mut menu))
            .inner;
        if ev.sort_changed {
            let keep: Vec<String> = self.sel.iter().filter_map(|&i| self.rows.get(i)).map(|r| r.key.clone()).collect();
            sort_rows(&mut self.rows, self.sort);
            self.sel = keep.iter().filter_map(|k| self.rows.iter().position(|r| &r.key == k)).collect();
        }
        if ev.interacted {
            self.focus = Pane::Left;
        }
        if let Some(i) = ev.right_select {
            self.sel.clear();
            self.sel.insert(i);
            self.anchor = Some(i);
        }
        if let Some(i) = ev.double {
            self.pending_click = None;
            let r = self.rows[i].clone();
            self.open_left_row(&r);
        } else if let Some((i, m)) = ev.clicked {
            apply_click(&mut self.sel, &mut self.anchor, i, m);
            let r = &self.rows[i];
            if !m.command && !m.shift {
                if !r.is_dir && archive::detect_by_name(&r.name).is_some() {
                    let p = PathBuf::from(&r.key);
                    if self.archive.as_ref().map(|a| a.path != p).unwrap_or(true) {
                        self.pending_click = Some((p, Instant::now()));
                    }
                } else {
                    self.pending_click = None;
                    self.archive = None;
                }
            }
        }
        if let Some(a) = ev.action {
            self.focus = Pane::Left;
            self.do_action(a);
        }
    }

    fn right_pane(&mut self, ui: &mut egui::Ui) {
        let mut act = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let can_up = self.archive.as_ref().is_some_and(|a| !a.cur.is_empty());
            if theme::icon_button(ui, Icon::Up, can_up).on_hover_text(tr("上一層", "Up one level")).clicked() {
                act = Some(Action::Up);
            }
            // 唯讀的位置列
            let text = match &self.archive {
                Some(a) => {
                    let mut s = ops::file_name(&a.path);
                    if !a.cur.is_empty() {
                        s.push_str(&format!("{}{}", std::path::MAIN_SEPARATOR, a.cur.replace('/', std::path::MAIN_SEPARATOR_STR)));
                    }
                    s
                }
                None => tr("（未開啟壓縮檔）", "(No archive open)").into(),
            };
            let w = ui.available_width() - theme::ICON_BUTTON.x - ui.spacing().item_spacing.x;
            let (rect, _) = ui.allocate_exact_size(vec2(w.max(60.0), 26.0), Sense::hover());
            let p = ui.painter();
            p.rect(rect, 6.0, WHITE, Stroke::new(1.0, theme::BORDER_DARK), egui::StrokeKind::Inside);
            let ir = egui::Rect::from_center_size(egui::pos2(rect.left() + 14.0, rect.center().y), vec2(16.0, 16.0));
            icons::paint(p, ir, Icon::App);
            let color = if self.archive.is_some() { TEXT } else { TEXT_WEAK };
            let galley = p.layout_no_wrap(text, egui::FontId::proportional(14.0), color);
            let p = p.with_clip_rect(rect.shrink2(vec2(6.0, 0.0)).intersect(p.clip_rect()));
            p.galley(egui::pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0), galley, color);
            if theme::icon_button(ui, Icon::Close, self.archive.is_some()).on_hover_text(tr("關閉壓縮檔", "Close archive")).clicked() {
                act = Some(Action::CloseArchive);
            }
        });
        if let Some(a) = act {
            self.focus = Pane::Right;
            self.do_action(a);
        }
        ui.add_space(2.0);

        let Some(a) = &mut self.archive else {
            theme::list_frame().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.vertical_centered(|ui| {
                    ui.add_space((ui.available_height() / 2.0 - 60.0).max(10.0));
                    let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                    icons::paint(ui.painter(), r, Icon::App);
                    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 140));
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("在左邊點選壓縮檔，這裡會顯示它的內容", "Click an archive on the left to see its contents here")).color(TEXT_WEAK));
                });
            });
            return;
        };
        let can_del = a.kind.can_delete_entries();
        let mut menu = |ui: &mut egui::Ui| -> Option<Action> {
            let mut r = None;
            if menu_item(ui, tr("開啟", "Open"), "Enter", true) {
                r = Some(Action::Open);
            }
            if menu_item(ui, tr("解壓縮到…", "Extract to…"), "", true) {
                r = Some(Action::ExtractTo);
            }
            ui.separator();
            if menu_item(ui, tr("從壓縮檔刪除", "Delete from archive"), "Del", can_del) {
                r = Some(Action::Delete);
            }
            if menu_item(ui, tr("全選", "Select all"), "Ctrl+A", true) {
                r = Some(Action::SelectAll);
            }
            r
        };
        let scroll = a.scroll_to.take();
        let ev = theme::list_frame()
            .show(ui, |ui| file_table(ui, "right-table", &a.rows, &a.sel, &mut a.sort, scroll, &mut menu))
            .inner;
        if ev.sort_changed {
            let keep = a.selected_keys();
            sort_rows(&mut a.rows, a.sort);
            a.sel = keep.iter().filter_map(|k| a.rows.iter().position(|r| &r.key == k)).collect();
        }
        if let Some(i) = ev.right_select {
            a.sel.clear();
            a.sel.insert(i);
            a.anchor = Some(i);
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
        if ev.interacted {
            self.focus = Pane::Right;
        }
        if let Some((archive, entry)) = open_entry {
            self.start(Op::OpenEntry { archive, entry });
        }
        if let Some(act) = ev.action {
            self.focus = Pane::Right;
            self.do_action(act);
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let left = match self.focus {
                Pane::Right if self.archive.is_some() => {
                    let a = self.archive.as_ref().unwrap();
                    let keys = a.selected_keys();
                    if keys.is_empty() {
                        trf!("{} 個項目", "{} items", a.rows.iter().filter(|r| !r.is_parent).count())
                    } else {
                        let size: u64 = a.sel.iter().filter_map(|&i| a.rows.get(i)).filter_map(|r| r.size).sum();
                        trf!("已選取 {} 個項目，共 {}", "{} items selected, {}", keys.len(), platform::format_size(size))
                    }
                }
                _ => {
                    let n = self.rows.iter().filter(|r| !r.is_parent).count();
                    let sel: Vec<&Row> = self.sel.iter().filter_map(|&i| self.rows.get(i)).filter(|r| !r.is_parent).collect();
                    if sel.is_empty() {
                        trf!("{n} 個項目", "{n} items")
                    } else {
                        let size: u64 = sel.iter().filter_map(|r| r.size).sum();
                        trf!("已選取 {} 個項目，共 {}", "{} items selected, {}", sel.len(), platform::format_size(size))
                    }
                }
            };
            ui.label(RichText::new(left).color(TEXT));
            if let Some(a) = &self.archive {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(a.summary()).color(TEXT_WEAK));
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    icons::paint(ui.painter(), r, Icon::App);
                });
            }
        });
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.any_modal() {
            return;
        }
        let keys = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::F5),
                i.modifiers.command && i.key_pressed(egui::Key::A),
                i.modifiers.command && i.key_pressed(egui::Key::F),
                i.modifiers.alt && i.key_pressed(egui::Key::A),
                i.modifiers.alt && i.key_pressed(egui::Key::E),
                i.modifiers.alt && i.key_pressed(egui::Key::T),
            )
        });
        let (del, back, enter, f5, ctrl_a, ctrl_f, alt_a, alt_e, alt_t) = keys;
        for (pressed, a) in [
            (del, Action::Delete),
            (back, Action::Up),
            (enter, Action::Open),
            (f5, Action::Refresh),
            (ctrl_a, Action::SelectAll),
            (ctrl_f, Action::Find),
            (alt_a, Action::Compress),
            (alt_e, Action::ExtractTo),
            (alt_t, Action::Test),
        ] {
            if pressed {
                self.do_action(a);
            }
        }
    }

    fn any_modal(&self) -> bool {
        self.ask_show.is_some()
            || self.compress_dlg.is_some()
            || self.extract_dlg.is_some()
            || self.about_open
            || self.settings.is_some()
            || self.browse_dlg.is_some()
            || self.confirm.is_some()
            || self.password.is_some()
            || self.message.is_some()
            || self.task.is_some()
    }

    fn handle_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect()
        });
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
            let dont_ask = &mut self.ask_dont_ask;
            present(false, ctx, root, &mut drawn, "ask-show", tr("顯示壓縮檔內容", "Show archive contents"), 400.0, |ui| {
                theme::message_body(ui, Icon::Question, |ui| {
                    ui.label(trf!("要在右邊顯示「{}」的內容嗎？", "Show the contents of \"{}\" on the right?", ops::file_name(&p)));
                    ui.add_space(10.0);
                    ui.checkbox(dont_ask, tr("每次都直接顯示內容，不再詢問", "Always show contents without asking"));
                });
                ui.add_space(10.0);
                match theme::dialog_buttons(ui, &[tr("是(Y)", "Yes"), tr("否(N)", "No")]) {
                    Some(0) => answer = Some(true),
                    Some(_) => answer = Some(false),
                    None => {}
                }
                ui.input(|i| {
                    if i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Y) {
                        answer = Some(true);
                    }
                    if i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::N) {
                        answer = Some(false);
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
            present(standalone, ctx, root, &mut drawn, "compress", tr("壓縮成檔案", "Add to archive"), 600.0, |ui| res = dlg.ui(ui));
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
                    if standalone {
                        self.close();
                    }
                }
                DlgResult::None => {}
            }
        }

        if let Some(dlg) = &mut self.extract_dlg {
            let mut res = DlgResult::None;
            present(standalone, ctx, root, &mut drawn, "extract", tr("解壓縮路徑和選項", "Extraction path and options"), 540.0, |ui| res = dlg.ui(ui));
            match res {
                DlgResult::Ok(op) => {
                    self.extract_dlg = None;
                    self.start(op);
                }
                DlgResult::Cancel => {
                    self.extract_dlg = None;
                    if standalone {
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
            egui::Window::new(tr("尋找檔案", "Find files"))
                .open(&mut open)
                .default_size([760.0, 460.0])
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
            if let UpdateState::Checking(rx) = &self.update {
                match rx.try_recv() {
                    Ok(r) => self.update = UpdateState::Done(r),
                    Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                }
            }
            let mut close = false;
            let mut check = false;
            let update = &self.update;
            present(false, ctx, root, &mut drawn, "about", tr("關於 AwayZip", "About AwayZip"), 900.0, |ui| {
                ui.horizontal_top(|ui| {
                    // ---- 左邊：程式資訊、檢查更新 ----
                    ui.allocate_ui_with_layout(vec2(340.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(340.0);
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                            icons::paint(ui.painter(), r, Icon::App);
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("AwayZip").size(22.0).strong().color(TEXT));
                                ui.label(tr("跨平台壓縮與解壓縮工具（Windows／macOS／Linux）", "Cross-platform archiver (Windows / macOS / Linux)"));
                            });
                        });
                        ui.add_space(10.0);
                        let key = |ui: &mut egui::Ui, s: &str| ui.label(RichText::new(s).color(TEXT_WEAK));
                        egui::Grid::new("about-info").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            key(ui, tr("版本", "Version"));
                            ui.label(RichText::new(env!("CARGO_PKG_VERSION")).color(TEXT));
                            ui.end_row();
                            key(ui, tr("編譯時間", "Built"));
                            ui.label(RichText::new(env!("AWAYZIP_BUILD_TIME")).color(TEXT));
                            ui.end_row();
                            key(ui, tr("作者", "Author"));
                            ui.label(RichText::new("Chih-Wei Su (Awaysu)").color(TEXT));
                            ui.end_row();
                            key(ui, "Email");
                            ui.label(RichText::new("awaysu@gmail.com").color(TEXT));
                            ui.end_row();
                            key(ui, tr("下載", "Download"));
                            ui.hyperlink_to(crate::update::PAGE_URL, crate::update::PAGE_URL);
                            ui.end_row();
                            key(ui, "Source Code");
                            ui.hyperlink_to(crate::update::SOURCE_URL, crate::update::SOURCE_URL);
                            ui.end_row();
                            key(ui, tr("授權", "License"));
                            ui.label(RichText::new(tr("MIT（RAR 解壓縮元件除外）", "MIT (except the RAR extraction component)")).color(TEXT));
                            ui.end_row();
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new(COPYRIGHT).color(TEXT));
                        ui.add_space(10.0);
                        let checking = matches!(update, UpdateState::Checking(_));
                        if ui
                            .add_enabled(!checking, egui::Button::new(if checking { tr("檢查中…", "Checking…") } else { tr("檢查更新", "Check for updates") }).min_size(vec2(110.0, 26.0)))
                            .clicked()
                        {
                            check = true;
                        }
                        if let UpdateState::Done(r) = update {
                            ui.add_space(6.0);
                            theme::list_frame().inner_margin(8).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                match r {
                                    None => {
                                        ui.label(tr("無法連線到更新伺服器，請稍後再試。", "Couldn't reach the update server. Please try again later."));
                                    }
                                    Some(i) if !i.update_available => {
                                        ui.label(trf!("目前已是最新版本（{}）。", "You have the latest version ({}).", env!("CARGO_PKG_VERSION")));
                                    }
                                    Some(i) => {
                                        ui.label(RichText::new(tr("有新版本可以下載。", "A new version is available.")).strong().color(TEXT));
                                        ui.label(trf!("目前版本：{}　最新版本：{}", "Current: {}   Latest: {}", env!("CARGO_PKG_VERSION"), i.latest_version));
                                        if !i.notes.is_empty() {
                                            ui.add_space(4.0);
                                            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| ui.label(RichText::new(&i.notes).color(TEXT_WEAK)));
                                        }
                                        if ui.button(tr("開啟下載頁", "Open download page")).clicked() {
                                            ui.ctx().open_url(egui::OpenUrl::new_tab(&i.page_url));
                                        }
                                    }
                                }
                            });
                        }
                    });
                    ui.add_space(12.0);
                    // ---- 右邊：支援格式、著作權與授權 ----
                    let right_w = ui.available_width();
                    ui.allocate_ui_with_layout(vec2(right_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(right_w);
                        theme::group(ui, tr("支援格式", "Supported formats"), |ui| {
                            egui::Grid::new("formats").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                                ui.label(RichText::new(tr("壓縮與解壓縮", "Create and extract")).color(TEXT_WEAK));
                                ui.label("ZIP, 7z, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST");
                                ui.end_row();
                                ui.label(RichText::new(tr("僅解壓縮", "Extract only")).color(TEXT_WEAK));
                                ui.label("RAR, ISO, GZ, BZ2, XZ, ZST");
                                ui.end_row();
                            });
                        });
                        ui.add_space(6.0);
                        theme::group(ui, tr("著作權、授權與商標", "Copyright, licenses and trademarks"), |ui| {
                            let h = (ui.ctx().content_rect().height() - 330.0).clamp(140.0, 300.0);
                            egui::ScrollArea::vertical().min_scrolled_height(h).max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                                ui.label(RichText::new(tr("第三方元件", "Third-party components")).strong().color(TEXT));
                                egui::Grid::new("licenses").num_columns(2).spacing([14.0, 3.0]).show(ui, |ui| {
                                    for (name, lic) in THIRD_PARTY {
                                        ui.label(RichText::new(*name).color(TEXT));
                                        ui.label(RichText::new(*lic).color(TEXT_WEAK));
                                        ui.end_row();
                                    }
                                });
                                ui.add_space(6.0);
                                ui.label(RichText::new(tr("RAR 解壓縮", "RAR extraction")).strong().color(TEXT));
                                ui.label(
                                    RichText::new(tr(
                                        "RAR 解壓縮使用 Alexander Roshal 的 unRAR 原始碼（著作權屬於 Alexander Roshal）。\
                                         依 unRAR 授權，這些原始碼只能用來處理 RAR 壓縮檔，不得用來開發與 RAR（WinRAR）相容的壓縮程式，\
                                         也不得重建專有的 RAR 壓縮演算法。所以 AwayZip 只能解壓縮 RAR，不能建立 RAR。",
                                        "RAR extraction uses the unRAR source code by Alexander Roshal (copyright Alexander Roshal). \
                                         Under the unRAR license, it may only be used to handle RAR archives. It may not be used to \
                                         develop a RAR (WinRAR) compatible archiver or to re-create the proprietary RAR compression \
                                         algorithm, so AwayZip can extract RAR archives but cannot create them.",
                                    ))
                                    .small()
                                    .color(TEXT_WEAK),
                                );
                                ui.add_space(6.0);
                                ui.label(RichText::new(tr("商標與免責聲明", "Trademarks and disclaimer")).strong().color(TEXT));
                                ui.label(
                                    RichText::new(tr(
                                        "RAR 與 WinRAR 是 Alexander Roshal 的商標；7-Zip 是 Igor Pavlov 的商標；Windows 是 Microsoft Corporation 的商標。\
                                         AwayZip 是獨立開發的軟體，與上述公司或個人沒有任何關係，也未獲得其認可。\n\
                                         本軟體依「現狀」提供，不附帶任何明示或默示的擔保。使用本軟體造成的資料遺失或其他損害，作者概不負責。",
                                        "RAR and WinRAR are trademarks of Alexander Roshal. 7-Zip is a trademark of Igor Pavlov. Windows is a \
                                         trademark of Microsoft Corporation. AwayZip is independent software and is not affiliated with or \
                                         endorsed by any of them.\n\
                                         This software is provided \"as is\", without warranty of any kind, express or implied. The author is \
                                         not liable for any data loss or other damage arising from its use.",
                                    ))
                                    .small()
                                    .color(TEXT_WEAK),
                                );
                            });
                        });
                    });
                });
                ui.add_space(8.0);
                let notices = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("THIRD-PARTY-NOTICES.txt")));
                let has_notices = notices.as_ref().is_some_and(|p| p.exists());
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(has_notices, egui::Button::new(tr("完整授權條款…", "Full license texts…")))
                        .on_disabled_hover_text(tr("找不到 THIRD-PARTY-NOTICES.txt", "THIRD-PARTY-NOTICES.txt not found"))
                        .clicked()
                        && let Some(p) = &notices
                    {
                        let _ = open::that_detached(p);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(theme::primary_button(tr("確定", "OK"))).clicked() {
                            close = true;
                        }
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)) {
                    close = true;
                }
            });
            if check {
                self.start_update_check();
            }
            if close {
                self.about_open = false;
                // 下次打開「關於」時重新開始（檢查中的會在背景結束，結果丟掉）
                self.update = UpdateState::Idle;
            }
        }

        if let Some(st) = &mut self.settings {
            let mut answer = None;
            present(false, ctx, root, &mut drawn, "settings", tr("設定", "Settings"), 460.0, |ui| {
                theme::group(ui, tr("語言 / Language", "Language / 語言"), |ui| {
                    ui.horizontal(|ui| {
                        for l in Lang::ALL {
                            ui.radio_value(&mut st.lang, l, l.label());
                        }
                    });
                });
                ui.add_space(6.0);
                theme::group(ui, tr("壓縮檔", "Archives"), |ui| {
                    ui.checkbox(&mut st.auto_show, tr("點選壓縮檔時直接顯示內容，不再詢問", "Show archive contents on click without asking"));
                });
                ui.add_space(6.0);
                theme::group(ui, tr("檔案總管右鍵選單", "File manager context menu"), |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        let c = if st.shell_installed { Color32::from_rgb(46, 158, 68) } else { Color32::from_rgb(170, 170, 170) };
                        ui.painter().circle_filled(r.center(), 5.0, c);
                        ui.label(if st.shell_installed { tr("已安裝", "Installed") } else { tr("未安裝", "Not installed") });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(st.shell_installed, egui::Button::new(tr("移除", "Remove"))).clicked() {
                                st.shell_status = Some(shell_integration::uninstall().unwrap_or_else(|e| trf!("失敗：{e}", "Failed: {e}")));
                                st.shell_installed = shell_integration::is_installed();
                            }
                            if ui.add_enabled(!st.shell_installed, egui::Button::new(tr("安裝", "Install"))).clicked() {
                                // 先套用選擇的語言，選單文字才會一致
                                crate::i18n::set(st.lang);
                                st.shell_status = Some(shell_integration::install().unwrap_or_else(|e| trf!("失敗：{e}", "Failed: {e}")));
                                crate::i18n::set(self.cfg.lang());
                                st.shell_installed = shell_integration::is_installed();
                            }
                        });
                    });
                    ui.label(
                        RichText::new(tr(
                            "選單項目：用AwayZip壓縮、用AwayZip壓縮成 \"名稱.zip\"、用AwayZip解壓縮、用AwayZip解壓縮到這",
                            "Menu items: Compress with AwayZip, Compress to \"name.zip\", Extract with AwayZip, Extract here",
                        ))
                        .small()
                        .color(TEXT_WEAK),
                    );
                    if let Some(s) = &st.shell_status {
                        ui.label(RichText::new(s).color(TEXT_WEAK));
                    }
                });
                ui.add_space(6.0);
                theme::group(ui, tr("預設開啟程式", "Default app"), |ui| {
                    let supported = !cfg!(target_os = "macos");
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        let c = if st.types_registered { Color32::from_rgb(46, 158, 68) } else { Color32::from_rgb(170, 170, 170) };
                        ui.painter().circle_filled(r.center(), 5.0, c);
                        ui.label(if st.types_registered {
                            tr("壓縮檔已關聯到 AwayZip", "Archives are associated with AwayZip")
                        } else {
                            tr("尚未關聯", "Not associated")
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(supported && st.types_registered, egui::Button::new(tr("取消關聯", "Remove"))).clicked() {
                                st.types_status = Some(shell_integration::assoc::unregister().unwrap_or_else(|e| trf!("失敗：{e}", "Failed: {e}")));
                                st.types_registered = shell_integration::assoc::is_registered();
                            }
                            if ui.add_enabled(supported, egui::Button::new(tr("用 AwayZip 開啟壓縮檔…", "Open archives with AwayZip…"))).clicked() {
                                crate::i18n::set(st.lang);
                                let r = shell_integration::assoc::register();
                                crate::i18n::set(self.cfg.lang());
                                if r.is_ok() {
                                    shell_integration::assoc::open_default_apps();
                                }
                                st.types_status = Some(r.unwrap_or_else(|e| trf!("失敗：{e}", "Failed: {e}")));
                                st.types_registered = shell_integration::assoc::is_registered();
                            }
                        });
                    });
                    ui.label(
                        RichText::new(if supported {
                            tr("ZIP、7z、RAR、TAR、GZ、BZ2、XZ、ZST 連按兩下就用 AwayZip 開啟", "Double-click ZIP, 7z, RAR, TAR, GZ, BZ2, XZ and ZST files to open them in AwayZip")
                        } else {
                            tr("macOS 目前不支援", "Not supported on macOS yet")
                        })
                        .small()
                        .color(TEXT_WEAK),
                    );
                    if let Some(s) = &st.types_status {
                        ui.label(RichText::new(s).color(TEXT_WEAK));
                    }
                });
                ui.add_space(8.0);
                match theme::dialog_buttons(ui, &[tr("確定", "OK"), tr("取消", "Cancel")]) {
                    Some(0) => answer = Some(true),
                    Some(_) => answer = Some(false),
                    None => {}
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
            if let Some(ok) = answer {
                let st = self.settings.take().unwrap();
                if ok {
                    let lang_changed = st.lang != self.cfg.lang();
                    self.cfg.language = Some(st.lang);
                    self.cfg.auto_show_archive = st.auto_show;
                    self.cfg.save();
                    crate::i18n::set(st.lang);
                    if lang_changed {
                        self.refresh_left();
                        if let Some(a) = &mut self.archive {
                            let keep = a.selected_keys();
                            a.rebuild();
                            a.sel = keep.iter().filter_map(|k| a.rows.iter().position(|r| &r.key == k)).collect();
                        }
                        // Linux／macOS 的選單文字寫在檔案裡，換語言要重新安裝（Windows 的 DLL 會自己讀設定）
                        if !cfg!(windows) && shell_integration::is_installed() {
                            let _ = shell_integration::install();
                        }
                    }
                }
            }
        }

        if let Some(b) = &mut self.browse_dlg {
            let mut answer = None;
            present(false, ctx, root, &mut drawn, "browse", tr("瀏覽資料夾", "Browse for folder"), 520.0, |ui| {
                b.ui(ui, 300.0);
                ui.add_space(6.0);
                match theme::dialog_buttons(ui, &[tr("確定", "OK"), tr("取消", "Cancel")]) {
                    Some(0) => answer = Some(true),
                    Some(_) => answer = Some(false),
                    None => {}
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
            if let Some(ok) = answer {
                let b = self.browse_dlg.take().unwrap();
                if ok {
                    self.navigate(b.target());
                }
            }
        }

        if let Some(c) = &self.confirm {
            let mut answer = None;
            let (title, body) = match c {
                Confirm::DeleteFiles(p) => (
                    tr("確認刪除", "Confirm delete"),
                    if p.len() == 1 {
                        trf!("確定要把「{}」移到資源回收筒嗎？", "Move \"{}\" to the Recycle Bin?", ops::file_name(&p[0]))
                    } else {
                        trf!("確定要把這 {} 個項目移到資源回收筒嗎？", "Move these {} items to the Recycle Bin?", p.len())
                    },
                ),
                Confirm::DeleteEntries(a, items) => (
                    tr("從壓縮檔刪除", "Delete from archive"),
                    trf!("確定要從「{}」刪除選取的 {} 個項目嗎？\n這個動作無法復原。", "Delete the {1} selected items from \"{0}\"?\nThis cannot be undone.", ops::file_name(a), items.len()),
                ),
            };
            present(false, ctx, root, &mut drawn, "confirm", title, 420.0, |ui| {
                theme::message_body(ui, Icon::Warning, |ui| {
                    ui.label(body);
                });
                ui.add_space(12.0);
                match theme::dialog_buttons(ui, &[tr("是(Y)", "Yes"), tr("否(N)", "No")]) {
                    Some(0) => answer = Some(true),
                    Some(_) => answer = Some(false),
                    None => {}
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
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
            present(standalone, ctx, root, &mut drawn, "password", tr("輸入密碼", "Enter password"), 420.0, |ui| {
                theme::message_body(ui, Icon::Lock, |ui| {
                    if let Some(a) = pp.op.archive() {
                        ui.label(trf!("「{}」已加密，請輸入密碼：", "\"{}\" is encrypted. Enter the password:", ops::file_name(a)));
                    }
                    if pp.wrong {
                        ui.colored_label(ui.visuals().error_fg_color, tr("密碼錯誤，請再試一次。", "Wrong password. Please try again."));
                    }
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut pp.text)
                            .password(!pp.show)
                            .desired_width(300.0)
                            .margin(Margin::symmetric(6, 4)),
                    );
                    r.request_focus();
                    ui.checkbox(&mut pp.show, tr("顯示密碼", "Show password"));
                });
                ui.add_space(8.0);
                match theme::dialog_buttons(ui, &[tr("確定", "OK"), tr("取消", "Cancel")]) {
                    Some(0) => answer = Some(true),
                    Some(_) => answer = Some(false),
                    None => {}
                }
                ui.input(|i| {
                    if i.key_pressed(egui::Key::Enter) {
                        answer = Some(true);
                    }
                    if i.key_pressed(egui::Key::Escape) {
                        answer = Some(false);
                    }
                });
            });
            if let Some(yes) = answer {
                let pp = self.password.take().unwrap();
                if yes {
                    self.start_with_password(pp.op, Some(pp.text));
                } else if standalone {
                    self.close();
                }
            }
        }

        if let Some(task) = &self.task {
            let waited = Duration::from_millis(task.progress.waited_ms.load(std::sync::atomic::Ordering::Relaxed));
            let elapsed = task.started.elapsed().saturating_sub(waited);
            let quiet = matches!(task.op, Op::List { .. }) && elapsed < Duration::from_millis(400);
            if let Some(c) = task.progress.conflict() {
                // 同名檔案：工作停在這裡，等使用者決定
                let mut cancel = false;
                present(standalone, ctx, root, &mut drawn, "overwrite", tr("檔案已存在", "File already exists"), 480.0, |ui| {
                    theme::message_body(ui, Icon::Warning, |ui| {
                        ui.label(tr("目的地已經有相同檔名的檔案：", "The destination already has a file with this name:"));
                        ui.add(egui::Label::new(RichText::new(ops::file_name(&c.target)).strong().color(TEXT)).truncate());
                        if let Some(dir) = c.target.parent() {
                            ui.add(egui::Label::new(RichText::new(dir.display().to_string()).color(TEXT_WEAK)).truncate());
                        }
                    });
                    ui.add_space(8.0);
                    let rename = trf!("解壓取新名稱 {}", "Extract with a new name: {}", ops::file_name(&c.renamed));
                    let choices = [
                        (tr("覆寫該檔案", "Overwrite this file"), Overwrite::Overwrite, false),
                        (tr("略過該檔案", "Skip this file"), Overwrite::Skip, false),
                        (rename.as_str(), Overwrite::Rename, false),
                        (tr("後續檔案都直接覆寫", "Overwrite all remaining files"), Overwrite::Overwrite, true),
                        (tr("後續檔案都直接略過", "Skip all remaining files"), Overwrite::Skip, true),
                        (tr("後續檔案都直接新名稱", "Use new names for all remaining files"), Overwrite::Rename, true),
                    ];
                    for (i, (label, how, rest)) in choices.into_iter().enumerate() {
                        if i == 3 {
                            ui.add_space(6.0);
                        }
                        if ui.add(egui::Button::new(label).truncate().min_size(vec2(ui.available_width(), 26.0))).clicked() {
                            task.progress.answer(how, rest);
                        }
                    }
                    ui.add_space(8.0);
                    if theme::dialog_buttons(ui, &[tr("取消", "Cancel")]).is_some() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        cancel = true;
                    }
                });
                if cancel {
                    task.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            } else if !quiet {
                let mut cancel = false;
                let p = &task.progress;
                let total = p.total.load(std::sync::atomic::Ordering::Relaxed);
                let done = p.done.load(std::sync::atomic::Ordering::Relaxed).min(total.max(1));
                let current = p.current.lock().map(|c| c.clone()).unwrap_or_default();
                let icon = match task.op {
                    Op::Compress { .. } => Icon::Compress,
                    Op::Test { .. } => Icon::Test,
                    Op::DeleteEntries { .. } | Op::DeleteFiles { .. } => Icon::Delete,
                    _ => Icon::Extract,
                };
                let title = task.op.title();
                present(standalone, ctx, root, &mut drawn, "progress", &title, 480.0, |ui| {
                    theme::message_body(ui, icon, |ui| {
                        ui.label(RichText::new(&title).strong().color(TEXT));
                        ui.add(egui::Label::new(RichText::new(&current).color(TEXT_WEAK)).truncate());
                    });
                    ui.add_space(8.0);
                    let frac = if total > 0 { (done as f32 / total as f32).min(1.0) } else { 0.0 };
                    let bar = egui::ProgressBar::new(frac).desired_height(18.0).corner_radius(2).fill(theme::ACCENT);
                    ui.add(if total > 0 { bar.show_percentage() } else { bar.animate(true) });
                    ui.add_space(4.0);
                    let remain = if done > 0 && total > done {
                        let secs = elapsed.as_secs_f64() * (total - done) as f64 / done as f64;
                        fmt_dur(secs as u64)
                    } else {
                        "--:--:--".into()
                    };
                    egui::Grid::new("progress-grid").num_columns(4).spacing([12.0, 4.0]).show(ui, |ui| {
                        ui.label(RichText::new(tr("已經過時間", "Elapsed")).color(TEXT_WEAK));
                        ui.label(fmt_dur(elapsed.as_secs()));
                        ui.label(RichText::new(tr("已處理", "Processed")).color(TEXT_WEAK));
                        ui.label(platform::format_size(done));
                        ui.end_row();
                        ui.label(RichText::new(tr("剩餘時間", "Remaining")).color(TEXT_WEAK));
                        ui.label(remain);
                        ui.label(RichText::new(tr("總計", "Total")).color(TEXT_WEAK));
                        ui.label(platform::format_size(total));
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    if theme::dialog_buttons(ui, &[tr("取消", "Cancel")]).is_some() {
                        cancel = true;
                    }
                });
                if cancel {
                    task.progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        if let Some(m) = &self.message {
            let mut close = false;
            let mut open_folder = false;
            present(standalone, ctx, root, &mut drawn, "message", &m.title, 440.0, |ui| {
                theme::message_body(ui, m.icon, |ui| {
                    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        ui.label(&m.body);
                    });
                });
                ui.add_space(10.0);
                let buttons: &[&str] = if m.open_folder.is_some() { &[tr("確定", "OK"), tr("開啟資料夾", "Open folder")] } else { &[tr("確定", "OK")] };
                match theme::dialog_buttons(ui, buttons) {
                    Some(0) => close = true,
                    Some(_) => open_folder = true,
                    None => {}
                }
                if ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
            if open_folder && let Some(f) = &m.open_folder {
                let _ = open::that_detached(f);
                close = true;
            }
            if close {
                self.message = None;
                if standalone {
                    self.close();
                }
            }
        }

        if standalone && !drawn {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(CHROME)).show(root, |_| {});
        }
    }
}

fn fmt_dur(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.finish_task();
        if !self.standalone {
            self.handle_drop(&ctx);
            self.keyboard(&ctx);
            egui::Panel::top("menubar")
                .frame(egui::Frame::new().fill(CHROME).inner_margin(Margin::symmetric(4, 2)))
                .show(ui, |ui| self.menu_bar(ui));
            egui::Panel::top("toolbar")
                .frame(
                    egui::Frame::new()
                        .fill(BAR)
                        .inner_margin(Margin::symmetric(8, 5))
                        .stroke(Stroke::new(1.0, BORDER)),
                )
                .show(ui, |ui| self.toolbar(ui));
            egui::Panel::bottom("status")
                .frame(egui::Frame::new().fill(BAR).inner_margin(Margin::symmetric(10, 4)).stroke(Stroke::new(1.0, BORDER)))
                .show(ui, |ui| self.status_bar(ui));
            let width = ui.available_width();
            egui::Panel::left("left")
                .resizable(true)
                .default_size(width * 0.5)
                .size_range(300.0..=(width - 300.0).max(300.0))
                .frame(egui::Frame::new().fill(CHROME).inner_margin(Margin { left: 6, right: 3, top: 6, bottom: 6 }))
                .show(ui, |ui| self.left_pane(ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(CHROME).inner_margin(Margin { left: 3, right: 6, top: 6, bottom: 6 }))
                .show(ui, |ui| self.right_pane(ui));
        }
        self.dialogs(&ctx, ui);
    }
}
