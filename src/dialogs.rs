//! 對話框：資料夾選擇器、壓縮成檔案、解壓縮到、尋找。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, RichText};

use crate::archive::{CompressOptions, Entry, Level, OutFormat, Overwrite, Selection};
use crate::ops::{self, Op};
use crate::platform;

// ---------------------------------------------------------------------------
// 資料夾選擇器（類似檔案總管）
// ---------------------------------------------------------------------------

pub struct FolderBrowser {
    pub dir: PathBuf,
    path_text: String,
    subdirs: Vec<String>,
    selected: Option<usize>,
    new_folder: Option<String>,
    pub error: Option<String>,
}

impl FolderBrowser {
    pub fn new(dir: PathBuf) -> Self {
        let mut b = Self { dir: PathBuf::new(), path_text: String::new(), subdirs: vec![], selected: None, new_folder: None, error: None };
        b.go(dir);
        b
    }

    pub fn go(&mut self, dir: PathBuf) {
        match std::fs::read_dir(&dir) {
            Ok(rd) => {
                let mut v: Vec<String> = rd
                    .flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                v.sort_by_key(|s| s.to_lowercase());
                self.subdirs = v;
                self.dir = dir;
                self.path_text = self.dir.display().to_string();
                self.selected = None;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("無法開啟 {}：{e}", dir.display())),
        }
    }

    /// 選取的資料夾（沒選就是目前資料夾）。
    pub fn target(&self) -> PathBuf {
        match self.selected {
            Some(i) => self.dir.join(&self.subdirs[i]),
            None => self.dir.clone(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(ui.scope_id().with("drive"))
                .width(70.0)
                .selected_text(drive_label(&self.dir))
                .show_ui(ui, |ui| {
                    for d in platform::drives() {
                        if ui.selectable_label(false, d.display().to_string()).clicked() {
                            self.go(d);
                        }
                    }
                });
            if ui.button("⬆").on_hover_text("上一層").clicked()
                && let Some(p) = self.dir.parent()
            {
                self.go(p.to_path_buf());
            }
            let r = ui.add(egui::TextEdit::singleline(&mut self.path_text).desired_width((ui.available_width() - 130.0).max(120.0)));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.go(PathBuf::from(self.path_text.trim()));
            }
            if ui.button("📁 新增資料夾").clicked() {
                self.new_folder = Some("新資料夾".into());
            }
        });
        if let Some(name) = &mut self.new_folder {
            let mut done = None;
            ui.horizontal(|ui| {
                ui.label("名稱：");
                let r = ui.text_edit_singleline(name);
                r.request_focus();
                if ui.button("建立").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    done = Some(true);
                }
                if ui.button("取消").clicked() {
                    done = Some(false);
                }
            });
            match done {
                Some(true) => {
                    let name = name.trim().to_string();
                    let p = self.dir.join(&name);
                    self.new_folder = None;
                    match std::fs::create_dir(&p) {
                        Ok(()) => {
                            let d = self.dir.clone();
                            self.go(d);
                            self.selected = self.subdirs.iter().position(|s| *s == name);
                        }
                        Err(e) => self.error = Some(format!("無法建立資料夾：{e}")),
                    }
                }
                Some(false) => self.new_folder = None,
                None => {}
            }
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show(
                ui,
                |ui| {
                    let mut go_to = None;
                    for (i, name) in self.subdirs.iter().enumerate() {
                        let r = ui.add(
                            egui::Button::selectable(self.selected == Some(i), format!("📁 {name}"))
                                .frame_when_inactive(false),
                        );
                        if r.double_clicked() {
                            go_to = Some(self.dir.join(name));
                        } else if r.clicked() {
                            self.selected = Some(i);
                        }
                    }
                    if self.subdirs.is_empty() {
                        ui.weak("（沒有子資料夾）");
                    }
                    if let Some(p) = go_to {
                        self.go(p);
                    }
                },
            );
        });
    }
}

fn drive_label(p: &Path) -> String {
    let s = p.display().to_string();
    if cfg!(windows) { s.chars().take(2).collect() } else { "/".into() }
}

// ---------------------------------------------------------------------------
// 壓縮成檔案
// ---------------------------------------------------------------------------

const SPLITS: [(&str, u64); 8] = [
    ("不分割", 0),
    ("10 MB", 10),
    ("100 MB", 100),
    ("650 MB（CD）", 650),
    ("700 MB（CD）", 700),
    ("4092 MB（FAT32）", 4092),
    ("4480 MB（DVD）", 4480),
    ("自訂", u64::MAX),
];

pub struct CompressDlg {
    pub sources: Vec<PathBuf>,
    name: String,
    dir_text: String,
    format: OutFormat,
    level: Level,
    password: String,
    password2: String,
    show_password: bool,
    split: usize,
    custom_mb: String,
    browse: Option<FolderBrowser>,
    error: Option<String>,
}

pub enum DlgResult<T> {
    None,
    Cancel,
    Ok(T),
}

impl CompressDlg {
    pub fn new(sources: Vec<PathBuf>, format: OutFormat, level: Level) -> Self {
        let dir = sources
            .first()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .unwrap_or_default();
        Self {
            name: ops::default_archive_name(&sources),
            sources,
            dir_text: dir.display().to_string(),
            format,
            level,
            password: String::new(),
            password2: String::new(),
            show_password: false,
            split: 0,
            custom_mb: "1024".into(),
            browse: None,
            error: None,
        }
    }

    fn dest(&self) -> PathBuf {
        PathBuf::from(self.dir_text.trim()).join(format!("{}.{}", self.name.trim(), self.format.ext()))
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> DlgResult<Op> {
        let mut result = DlgResult::None;
        let n = self.sources.len();
        ui.label(if n == 1 {
            format!("要壓縮：{}", ops::file_name(&self.sources[0]))
        } else {
            format!("要壓縮：{n} 個項目")
        });
        ui.add_space(6.0);
        egui::Grid::new("compress-grid").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
            ui.label("壓縮檔名稱：");
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(260.0));
                if ui.memory(|m| m.focused().is_none()) && self.browse.is_none() {
                    r.request_focus();
                }
                ui.label(format!(".{}", self.format.ext()));
            });
            ui.end_row();

            ui.label("儲存位置：");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.dir_text).desired_width(260.0));
                if ui.button("瀏覽…").clicked() {
                    self.browse = match self.browse.take() {
                        Some(_) => None,
                        None => Some(FolderBrowser::new(PathBuf::from(self.dir_text.trim()))),
                    };
                }
            });
            ui.end_row();

            ui.label("壓縮格式：");
            egui::ComboBox::from_id_salt("fmt").selected_text(self.format.label()).show_ui(ui, |ui| {
                for f in OutFormat::ALL {
                    ui.selectable_value(&mut self.format, f, f.label());
                }
            });
            ui.end_row();

            ui.label("壓縮等級：");
            ui.add_enabled_ui(self.format != OutFormat::Tar, |ui| {
                egui::ComboBox::from_id_salt("lvl").selected_text(self.level.label()).show_ui(ui, |ui| {
                    for l in Level::ALL {
                        ui.selectable_value(&mut self.level, l, l.label());
                    }
                });
            });
            ui.end_row();

            if self.format == OutFormat::SevenZ {
                ui.label("密碼：");
                ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .password(!self.show_password)
                        .hint_text("不設定密碼")
                        .desired_width(220.0),
                );
                ui.end_row();
                ui.label("確認密碼：");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.password2)
                            .password(!self.show_password)
                            .desired_width(220.0),
                    );
                    ui.checkbox(&mut self.show_password, "顯示");
                });
                ui.end_row();
                ui.label("分割大小：");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("split").selected_text(SPLITS[self.split].0).show_ui(ui, |ui| {
                        for (i, (label, _)) in SPLITS.iter().enumerate() {
                            ui.selectable_value(&mut self.split, i, *label);
                        }
                    });
                    if SPLITS[self.split].1 == u64::MAX {
                        ui.add(egui::TextEdit::singleline(&mut self.custom_mb).desired_width(70.0));
                        ui.label("MB");
                    }
                });
                ui.end_row();
            }
        });
        if let Some(b) = &mut self.browse {
            ui.add_space(4.0);
            b.ui(ui, 160.0);
            if ui.button("使用這個資料夾").clicked() {
                self.dir_text = b.target().display().to_string();
                self.browse = None;
            }
        }
        if self.format == OutFormat::SevenZ && !self.password.is_empty() {
            ui.weak("使用 AES-256 加密，檔名也會一併加密。");
        }
        if self.dest().exists() {
            ui.colored_label(ui.visuals().warn_fg_color, "⚠ 檔案已存在，將會覆寫。");
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("  取消  ").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    result = DlgResult::Cancel;
                }
                let ok = ui.button(RichText::new("  確定  ").strong()).clicked()
                    || (ui.input(|i| i.key_pressed(egui::Key::Enter)) && self.browse.is_none());
                if ok {
                    match self.validate() {
                        Ok(op) => result = DlgResult::Ok(op),
                        Err(e) => self.error = Some(e),
                    }
                }
            });
        });
        result
    }

    fn validate(&self) -> Result<Op, String> {
        if self.name.trim().is_empty() {
            return Err("請輸入壓縮檔名稱".into());
        }
        if self.dir_text.trim().is_empty() {
            return Err("請輸入儲存位置".into());
        }
        let is7z = self.format == OutFormat::SevenZ;
        if is7z && self.password != self.password2 {
            return Err("兩次輸入的密碼不一樣".into());
        }
        let split_size = if is7z {
            match SPLITS[self.split].1 {
                0 => None,
                u64::MAX => {
                    let mb: f64 = self.custom_mb.trim().parse().map_err(|_| "分割大小請輸入數字".to_string())?;
                    if mb <= 0.0 {
                        return Err("分割大小必須大於 0".into());
                    }
                    Some((mb * 1024.0 * 1024.0) as u64)
                }
                mb => Some(mb * 1024 * 1024),
            }
        } else {
            None
        };
        Ok(Op::Compress {
            sources: self.sources.clone(),
            dest: self.dest(),
            opts: CompressOptions {
                format: self.format,
                level: self.level,
                password: (is7z && !self.password.is_empty()).then(|| self.password.clone()),
                split_size,
            },
        })
    }

    pub fn format(&self) -> OutFormat {
        self.format
    }
    pub fn level(&self) -> Level {
        self.level
    }
}

// ---------------------------------------------------------------------------
// 解壓縮到
// ---------------------------------------------------------------------------

pub struct ExtractDlg {
    archives: Vec<PathBuf>,
    selection: Selection,
    browser: FolderBrowser,
    make_sub: bool,
    sub_name: String,
    overwrite: Overwrite,
}

impl ExtractDlg {
    pub fn new(archives: Vec<PathBuf>, selection: Selection) -> Self {
        let dir = archives.first().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        let sub_name = archives.first().map(|a| ops::split_ext(&ops::file_name(a)).0).unwrap_or_default();
        Self { archives, selection, browser: FolderBrowser::new(dir), make_sub: true, sub_name, overwrite: Overwrite::Overwrite }
    }

    fn jobs(&self) -> Vec<(PathBuf, PathBuf)> {
        let base = self.browser.target();
        if self.archives.len() == 1 {
            let d = if self.make_sub && !self.sub_name.trim().is_empty() { base.join(self.sub_name.trim()) } else { base };
            vec![(self.archives[0].clone(), d)]
        } else {
            self.archives
                .iter()
                .map(|a| {
                    let d = if self.make_sub { base.join(ops::split_ext(&ops::file_name(a)).0) } else { base.clone() };
                    (a.clone(), d)
                })
                .collect()
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> DlgResult<Op> {
        let mut result = DlgResult::None;
        if self.archives.len() == 1 {
            ui.label(format!("壓縮檔：{}", ops::file_name(&self.archives[0])));
        } else {
            ui.label(format!("壓縮檔：{} 個", self.archives.len()));
        }
        if !self.selection.items.is_empty() {
            ui.label(format!("只解壓縮選取的 {} 個項目", self.selection.items.len()));
        }
        ui.add_space(4.0);
        ui.label(RichText::new("選擇要解壓縮到的位置：").strong());
        let screen_h = ui.ctx().content_rect().height();
        let list_h = (ui.available_height() - 190.0).min(screen_h - 340.0).clamp(100.0, 360.0);
        self.browser.ui(ui, list_h);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if self.archives.len() == 1 {
                ui.checkbox(&mut self.make_sub, "建立資料夾：");
                ui.add_enabled(self.make_sub, egui::TextEdit::singleline(&mut self.sub_name).desired_width(220.0));
            } else {
                ui.checkbox(&mut self.make_sub, "每個壓縮檔各自建立同名資料夾");
            }
        });
        ui.horizontal(|ui| {
            ui.label("檔案已存在時：");
            ui.radio_value(&mut self.overwrite, Overwrite::Overwrite, "覆寫");
            ui.radio_value(&mut self.overwrite, Overwrite::Skip, "略過");
        });
        let jobs = self.jobs();
        let dest_text = jobs.first().map(|j| j.1.display().to_string()).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label("解壓縮到：");
            ui.add(egui::Label::new(RichText::new(&dest_text).strong()).truncate()).on_hover_text(&dest_text);
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("  取消  ").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    result = DlgResult::Cancel;
                }
                if ui.button(RichText::new("  解壓縮  ").strong()).clicked() {
                    result = DlgResult::Ok(Op::Extract { jobs, selection: self.selection.clone(), overwrite: self.overwrite });
                }
            });
        });
        result
    }
}

// ---------------------------------------------------------------------------
// 尋找
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct FindHit {
    pub name: String,
    /// 所在位置（資料夾路徑或壓縮檔內路徑）
    pub location: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<chrono::NaiveDateTime>,
    /// 檔案系統中的完整路徑（在壓縮檔內則為 None）
    pub path: Option<PathBuf>,
    /// 壓縮檔內的完整路徑
    pub entry: Option<String>,
}

pub enum FindAction {
    None,
    Close,
    RevealFile(PathBuf),
    RevealEntry(String),
}

pub struct FindDlg {
    pub pattern: String,
    pub in_archive: bool,
    pub hits: Arc<Mutex<Vec<FindHit>>>,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    selected: Option<usize>,
    status: String,
}

impl Default for FindDlg {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            in_archive: false,
            hits: Default::default(),
            running: Default::default(),
            cancel: Default::default(),
            selected: None,
            status: String::new(),
        }
    }
}

/// 萬用字元比對（* 與 ?），不分大小寫；沒有萬用字元時用「包含」。
pub fn matches(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    if !p.iter().any(|c| *c == '*' || *c == '?') {
        let ps: String = p.iter().collect();
        let ns: String = n.iter().collect();
        return ns.contains(&ps);
    }
    // 動態規劃比對
    let (mut pi, mut ni, mut star, mut mark) = (0usize, 0usize, None::<usize>, 0usize);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

impl FindDlg {
    fn start(&mut self, base: PathBuf, archive_entries: Option<(String, Vec<Entry>)>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.hits = Default::default();
        self.selected = None;
        let pattern = self.pattern.trim().to_string();
        if pattern.is_empty() {
            return;
        }
        if let Some((arc_name, entries)) = archive_entries {
            let mut v = Vec::new();
            for e in entries {
                let name = e.path.rsplit('/').next().unwrap_or(&e.path).to_string();
                if matches(&pattern, &name) {
                    let loc = e.path.rfind('/').map(|i| e.path[..i].to_string()).unwrap_or_default();
                    v.push(FindHit {
                        name,
                        location: format!("{arc_name}\\{loc}"),
                        is_dir: e.is_dir,
                        size: e.size,
                        modified: e.modified,
                        path: None,
                        entry: Some(e.path.clone()),
                    });
                }
            }
            self.status = format!("找到 {} 個項目", v.len());
            *self.hits.lock().unwrap() = v;
            return;
        }
        let (hits, running, cancel) = (self.hits.clone(), self.running.clone(), self.cancel.clone());
        running.store(true, Ordering::Relaxed);
        self.status = "搜尋中…".into();
        std::thread::spawn(move || {
            for e in walkdir::WalkDir::new(&base).min_depth(1).into_iter().flatten() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if matches(&pattern, &name) {
                    let meta = e.metadata().ok();
                    let hit = FindHit {
                        name,
                        location: e.path().parent().map(|p| p.display().to_string()).unwrap_or_default(),
                        is_dir: e.file_type().is_dir(),
                        size: meta.as_ref().filter(|m| m.is_file()).map(|m| m.len()).unwrap_or(0),
                        modified: meta
                            .and_then(|m| m.modified().ok())
                            .and_then(crate::archive::system_time_to_naive),
                        path: Some(e.path().to_path_buf()),
                        entry: None,
                    };
                    let mut h = hits.lock().unwrap();
                    h.push(hit);
                    if h.len() >= 10_000 {
                        break;
                    }
                }
            }
            running.store(false, Ordering::Relaxed);
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, base: &Path, archive: Option<(String, Vec<Entry>)>) -> FindAction {
        let mut action = FindAction::None;
        let has_archive = archive.is_some();
        if !has_archive {
            self.in_archive = false;
        }
        ui.horizontal(|ui| {
            ui.label("名稱：");
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.pattern)
                    .hint_text("例如 *.txt 或 報告")
                    .desired_width(260.0),
            );
            let go = ui.button("🔍 尋找").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if self.running.load(Ordering::Relaxed) && ui.button("停止").clicked() {
                self.cancel.store(true, Ordering::Relaxed);
            }
            if go {
                let arc = if self.in_archive { archive.clone() } else { None };
                self.start(base.to_path_buf(), arc);
            }
        });
        ui.horizontal(|ui| {
            ui.label("範圍：");
            ui.radio_value(&mut self.in_archive, false, format!("目前資料夾（含子資料夾）：{}", base.display()));
        });
        ui.horizontal(|ui| {
            ui.label("          ");
            ui.add_enabled_ui(has_archive, |ui| {
                ui.radio_value(&mut self.in_archive, true, "目前開啟的壓縮檔內容");
            });
        });
        let hits = self.hits.lock().unwrap().clone();
        if self.running.load(Ordering::Relaxed) {
            self.status = format!("搜尋中…已找到 {} 個", hits.len());
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        } else if self.status.starts_with("搜尋中") {
            self.status = format!("找到 {} 個項目{}", hits.len(), if hits.len() >= 10_000 { "（已達上限）" } else { "" });
        }
        ui.label(&self.status);
        ui.separator();
        let avail = ui.available_height() - 36.0;
        egui::ScrollArea::both().max_height(avail).auto_shrink([false, false]).show(ui, |ui| {
            use egui_extras::{Column, TableBuilder};
            TableBuilder::new(ui)
                .id_salt("find-table")
                .striped(true)
                .resizable(true)
                .sense(egui::Sense::click())
                .column(Column::initial(200.0).at_least(80.0).clip(true))
                .column(Column::initial(260.0).at_least(80.0).clip(true))
                .column(Column::initial(80.0))
                .column(Column::remainder().at_least(100.0))
                .header(20.0, |mut h| {
                    for t in ["名稱", "位置", "大小", "修改日期"] {
                        h.col(|ui| {
                            ui.strong(t);
                        });
                    }
                })
                .body(|body| {
                    body.rows(20.0, hits.len(), |mut row| {
                        let i = row.index();
                        let h = &hits[i];
                        row.set_selected(self.selected == Some(i));
                        row.col(|ui| {
                            ui.add(egui::Label::new(format!("{} {}", if h.is_dir { "📁" } else { "📄" }, h.name)).selectable(false).truncate());
                        });
                        row.col(|ui| {
                            ui.add(egui::Label::new(&h.location).selectable(false).truncate());
                        });
                        row.col(|ui| {
                            if !h.is_dir {
                                ui.add(egui::Label::new(platform::format_size(h.size)).selectable(false));
                            }
                        });
                        row.col(|ui| {
                            ui.add(egui::Label::new(platform::format_time(h.modified)).selectable(false));
                        });
                        let r = row.response();
                        if r.double_clicked() {
                            action = match (&h.path, &h.entry) {
                                (Some(p), _) => FindAction::RevealFile(p.clone()),
                                (None, Some(e)) => FindAction::RevealEntry(e.clone()),
                                _ => FindAction::None,
                            };
                        } else if r.clicked() {
                            self.selected = Some(i);
                        }
                    });
                });
        });
        ui.horizontal(|ui| {
            ui.weak("連按兩下結果可跳到該位置");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("關閉").clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                    action = FindAction::Close;
                }
            });
        });
        action
    }
}
