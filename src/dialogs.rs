//! 對話框：資料夾選擇器、壓縮成檔案、解壓縮到、尋找。

use crate::i18n::tr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Margin, RichText, Sense, Stroke, vec2};

use crate::archive::{CompressOptions, Entry, Level, OutFormat, Overwrite, Selection};
use crate::icons::{self, Icon};
use crate::ops::{self, Op};
use crate::platform;
use crate::theme::{self, TEXT, TEXT_WEAK};

pub enum DlgResult<T> {
    None,
    Cancel,
    Ok(T),
}

fn field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).margin(Margin::symmetric(6, 4))
}

/// 清單中的一列（圖示 + 文字），回傳 Response。
fn list_row(ui: &mut egui::Ui, icon: Icon, text: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if selected {
            p.rect(rect, 0.0, theme::SELECTED, Stroke::new(1.0, theme::SELECTED_BORDER), egui::StrokeKind::Inside);
        } else if resp.hovered() {
            p.rect_filled(rect, 0.0, theme::HOVER);
        }
        let ir = egui::Rect::from_center_size(egui::pos2(rect.left() + 14.0, rect.center().y), vec2(16.0, 16.0));
        icons::paint(p, ir, icon);
        let galley = p.layout_no_wrap(text.to_string(), egui::FontId::proportional(13.5), TEXT);
        p.galley(egui::pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
    }
    resp
}

// ---------------------------------------------------------------------------
// 資料夾選擇器（類似檔案總管）
// ---------------------------------------------------------------------------

/// 路徑欄後面的「…」按鈕：呼叫系統的選資料夾對話框。
/// 沒有系統對話框的平台會改開（或收起）程式內建的資料夾選擇器 `inline`。
/// 用系統對話框選好資料夾時回傳 true。
fn browse_button(ui: &mut egui::Ui, title: &str, text: &mut String, inline: &mut Option<FolderBrowser>) -> bool {
    if ui.add(egui::Button::new("…").min_size(vec2(32.0, 0.0))).on_hover_text(tr("選擇資料夾", "Choose a folder")).clicked() {
        let cur = PathBuf::from(text.trim());
        match crate::platform::pick_folder(title, &cur) {
            Ok(Some(p)) => {
                *text = p.display().to_string();
                return true;
            }
            Ok(None) => {}
            Err(()) => *inline = if inline.is_some() { None } else { Some(FolderBrowser::new(cur)) },
        }
    }
    false
}

/// 程式內建資料夾選擇器（只在沒有系統對話框時出現）；選好回傳資料夾。
fn inline_browser(ui: &mut egui::Ui, inline: &mut Option<FolderBrowser>) -> Option<PathBuf> {
    let b = inline.as_mut()?;
    ui.add_space(4.0);
    b.ui(ui, 150.0);
    if ui.button(tr("使用這個資料夾", "Use this folder")).clicked() {
        let p = b.target();
        *inline = None;
        return Some(p);
    }
    None
}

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
            Err(e) => self.error = Some(trf!("無法開啟 {}：{e}", "Cannot open {}: {e}", dir.display())),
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
            ui.spacing_mut().item_spacing.x = 4.0;
            egui::ComboBox::from_id_salt(ui.scope_id().with("drive"))
                .width(56.0)
                .selected_text(drive_label(&self.dir))
                .show_ui(ui, |ui| {
                    for d in platform::drives() {
                        if ui.selectable_label(false, d.display().to_string()).clicked() {
                            self.go(d);
                        }
                    }
                });
            if theme::icon_button(ui, Icon::Up, self.dir.parent().is_some()).on_hover_text(tr("上一層", "Up one level")).clicked()
                && let Some(p) = self.dir.parent()
            {
                self.go(p.to_path_buf());
            }
            let w = (ui.available_width() - 100.0).max(120.0);
            let r = ui.add(field(&mut self.path_text).desired_width(w));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.go(PathBuf::from(self.path_text.trim()));
            }
            if ui.button(tr("新增資料夾", "New folder")).clicked() {
                self.new_folder = Some(tr("新資料夾", "New folder").into());
            }
        });
        if let Some(name) = &mut self.new_folder {
            let mut done = None;
            ui.horizontal(|ui| {
                ui.label(tr("資料夾名稱：", "Folder name:"));
                let r = ui.add(field(name).desired_width(200.0));
                r.request_focus();
                if ui.button(tr("建立", "Create")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    done = Some(true);
                }
                if ui.button(tr("取消", "Cancel")).clicked() {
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
                        Err(e) => self.error = Some(trf!("無法建立資料夾：{e}", "Cannot create folder: {e}")),
                    }
                }
                Some(false) => self.new_folder = None,
                None => {}
            }
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        theme::list_frame().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("folder-list")
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut go_to = None;
                    if let Some(parent) = self.dir.parent()
                        && list_row(ui, Icon::Up, "..", false).double_clicked()
                    {
                        go_to = Some(parent.to_path_buf());
                    }
                    for (i, name) in self.subdirs.iter().enumerate() {
                        let r = list_row(ui, Icon::Folder, name, self.selected == Some(i));
                        if r.double_clicked() {
                            go_to = Some(self.dir.join(name));
                        } else if r.clicked() {
                            self.selected = if self.selected == Some(i) { None } else { Some(i) };
                        }
                    }
                    if let Some(p) = go_to {
                        self.go(p);
                    }
                });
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
    ("", 0),
    ("10 MB", 10),
    ("100 MB", 100),
    ("650 MB (CD)", 650),
    ("700 MB (CD)", 700),
    ("4092 MB (FAT32)", 4092),
    ("4480 MB (DVD)", 4480),
    ("", u64::MAX),
];

fn split_label(i: usize) -> &'static str {
    match SPLITS[i].1 {
        0 => tr("不分割", "No split"),
        u64::MAX => tr("自訂大小", "Custom size"),
        _ => SPLITS[i].0,
    }
}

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
    focused: bool,
}

impl CompressDlg {
    pub fn new(sources: Vec<PathBuf>, format: OutFormat, level: Level) -> Self {
        let dir = sources.first().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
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
            focused: false,
        }
    }

    fn dest(&self) -> PathBuf {
        PathBuf::from(self.dir_text.trim()).join(format!("{}.{}", self.name.trim(), self.format.ext()))
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> DlgResult<Op> {
        let mut result = DlgResult::None;
        let n = self.sources.len();
        let what = if n == 1 { ops::file_name(&self.sources[0]) } else { trf!("{n} 個項目", "{n} items") };

        theme::group(ui, tr("壓縮檔名稱和位置", "Archive name and location"), |ui| {
            egui::Grid::new("compress-name").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label(tr("要壓縮：", "Source:"));
                ui.label(RichText::new(&what).color(TEXT));
                ui.end_row();
                ui.label(tr("壓縮檔名稱：", "Archive name:"));
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 70.0).max(160.0);
                    let r = ui.add(field(&mut self.name).desired_width(w));
                    if !self.focused {
                        r.request_focus();
                        self.focused = true;
                    }
                    ui.label(RichText::new(format!(".{}", self.format.ext())).color(TEXT_WEAK));
                });
                ui.end_row();
                ui.label(tr("儲存位置：", "Save to:"));
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 70.0).max(160.0);
                    ui.add(field(&mut self.dir_text).desired_width(w));
                    let _ = browse_button(ui, tr("選擇儲存位置：", "Choose where to save the archive:"), &mut self.dir_text, &mut self.browse);
                });
                ui.end_row();
            });
            if let Some(p) = inline_browser(ui, &mut self.browse) {
                self.dir_text = p.display().to_string();
            }
        });
        ui.add_space(6.0);

        let is7z = self.format == OutFormat::SevenZ;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            theme::group(ui, tr("壓縮檔格式", "Archive format"), |ui| {
                egui::Grid::new("fmt-grid").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                    for (i, f) in OutFormat::ALL.into_iter().enumerate() {
                        ui.radio_value(&mut self.format, f, f.label().to_uppercase());
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            });
            ui.add_space(6.0);
            theme::group(ui, tr("壓縮方式", "Compression"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("壓縮等級：", "Level:"));
                    ui.add_enabled_ui(self.format != OutFormat::Tar, |ui| {
                        egui::ComboBox::from_id_salt("lvl").width(120.0).selected_text(self.level.label()).show_ui(ui, |ui| {
                            for l in Level::ALL {
                                ui.selectable_value(&mut self.level, l, l.label());
                            }
                        });
                    });
                });
            });

            let ui = &mut cols[1];
            ui.add_enabled_ui(is7z, |ui| {
                theme::group(ui, tr("設定密碼（7z）", "Password (7z)"), |ui| {
                    egui::Grid::new("pw-grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("密碼：", "Password:"));
                        ui.add(field(&mut self.password).password(!self.show_password).hint_text(tr("不設定", "None")).desired_width(170.0));
                        ui.end_row();
                        ui.label(tr("確認密碼：", "Confirm:"));
                        ui.add(field(&mut self.password2).password(!self.show_password).desired_width(170.0));
                        ui.end_row();
                    });
                    ui.checkbox(&mut self.show_password, tr("顯示密碼", "Show password"));
                    if is7z && !self.password.is_empty() {
                        ui.label(RichText::new(tr("使用 AES-256 加密，檔名也會加密", "AES-256 encryption; file names are encrypted too")).small().color(TEXT_WEAK));
                    }
                });
                ui.add_space(6.0);
                theme::group(ui, tr("分割成多個檔案（7z）", "Split into volumes (7z)"), |ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("split").width(150.0).selected_text(split_label(self.split)).show_ui(ui, |ui| {
                            for (i, (label, _)) in SPLITS.iter().enumerate() {
                                ui.selectable_value(&mut self.split, i, if label.is_empty() { split_label(i) } else { label });
                            }
                        });
                        if SPLITS[self.split].1 == u64::MAX {
                            ui.add(field(&mut self.custom_mb).desired_width(60.0));
                            ui.label("MB");
                        }
                    });
                });
            });
        });

        if self.dest_is_source() {
            ui.add_space(4.0);
            ui.colored_label(ui.visuals().error_fg_color, tr("壓縮檔不能和要壓縮的檔案同名，請換一個名稱。", "The archive can't have the same name as a file being compressed. Choose another name."));
        } else if self.dest().exists() {
            ui.add_space(4.0);
            ui.colored_label(ui.visuals().warn_fg_color, tr("檔案已存在，將會覆寫。", "The file already exists and will be overwritten."));
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.add_space(8.0);
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && self.browse.is_none();
        match theme::dialog_buttons(ui, &[tr("確定", "OK"), tr("取消", "Cancel")]) {
            Some(0) => result = self.submit(),
            Some(_) => result = DlgResult::Cancel,
            None if enter => result = self.submit(),
            None => {}
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            result = DlgResult::Cancel;
        }
        result
    }

    fn submit(&mut self) -> DlgResult<Op> {
        match self.validate() {
            Ok(op) => DlgResult::Ok(op),
            Err(e) => {
                self.error = Some(e);
                DlgResult::None
            }
        }
    }

    /// 輸出檔就是要壓縮的檔案之一（壓縮時會蓋掉正在讀取的原檔）
    fn dest_is_source(&self) -> bool {
        let d = self.dest();
        let d = std::fs::canonicalize(&d).unwrap_or(d);
        self.sources.iter().any(|s| std::fs::canonicalize(s).map(|s| s == d).unwrap_or(false))
    }

    fn validate(&self) -> Result<Op, String> {
        if self.name.trim().is_empty() {
            return Err(tr("請輸入壓縮檔名稱", "Enter an archive name").into());
        }
        if self.dest_is_source() {
            return Err(tr("壓縮檔不能和要壓縮的檔案同名，請換一個名稱。", "The archive can't have the same name as a file being compressed. Choose another name.").into());
        }
        if self.dir_text.trim().is_empty() {
            return Err(tr("請輸入儲存位置", "Enter a destination folder").into());
        }
        let is7z = self.format == OutFormat::SevenZ;
        if is7z && self.password != self.password2 {
            return Err(tr("兩次輸入的密碼不一樣", "The passwords do not match").into());
        }
        let split_size = if is7z {
            match SPLITS[self.split].1 {
                0 => None,
                u64::MAX => {
                    let mb: f64 = self.custom_mb.trim().parse().map_err(|_| tr("分割大小請輸入數字", "Split size must be a number").to_string())?;
                    if mb <= 0.0 {
                        return Err(tr("分割大小必須大於 0", "Split size must be greater than 0").into());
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
    /// 「先建立資料夾」要建在哪個資料夾底下
    base: PathBuf,
    make_sub: bool,
    overwrite: Overwrite,
    dest_text: String,
    /// 上次自動填入目的地時的（資料夾, 建立子資料夾）
    last_auto: Option<(PathBuf, bool)>,
    browse: Option<FolderBrowser>,
    error: Option<String>,
}

impl ExtractDlg {
    pub fn new(archives: Vec<PathBuf>, selection: Selection) -> Self {
        let dir = archives.first().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        Self {
            archives,
            selection,
            base: dir,
            make_sub: true,
            overwrite: Overwrite::Ask,
            dest_text: String::new(),
            last_auto: None,
            browse: None,
            error: None,
        }
    }

    fn stem(a: &Path) -> String {
        ops::split_ext(&ops::file_name(a)).0
    }

    /// 選取的資料夾或「建立子資料夾」改變時，自動更新目的地；使用者自己改的則保留。
    fn sync_dest(&mut self) {
        let key = (self.base.clone(), self.make_sub);
        if self.last_auto.as_ref() == Some(&key) {
            return;
        }
        let mut d = key.0.clone();
        if self.make_sub && self.archives.len() == 1 {
            d = d.join(Self::stem(&self.archives[0]));
        }
        self.dest_text = d.display().to_string();
        self.last_auto = Some(key);
    }

    fn jobs(&self) -> Vec<(PathBuf, PathBuf)> {
        let base = PathBuf::from(self.dest_text.trim());
        if self.archives.len() == 1 {
            vec![(self.archives[0].clone(), base)]
        } else {
            self.archives
                .iter()
                .map(|a| (a.clone(), if self.make_sub { base.join(Self::stem(a)) } else { base.clone() }))
                .collect()
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> DlgResult<Op> {
        let mut result = DlgResult::None;
        self.sync_dest();
        ui.label(tr("目的地路徑（不存在時會自動建立）：", "Destination path (created if it doesn't exist):"));
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 40.0).max(160.0);
            ui.add(field(&mut self.dest_text).desired_width(w));
            // 用「…」選了新資料夾：以它為基準，「先建立資料夾」會建在它底下
            if browse_button(ui, tr("選擇解壓縮的目的地：", "Choose where to extract:"), &mut self.dest_text, &mut self.browse) {
                self.base = PathBuf::from(self.dest_text.trim());
                self.last_auto = None;
                self.sync_dest();
            }
        });
        if let Some(p) = inline_browser(ui, &mut self.browse) {
            self.base = p;
            self.last_auto = None;
            self.sync_dest();
        }
        ui.add_space(8.0);
        theme::group(ui, tr("覆寫方式", "Overwrite mode"), |ui| {
            ui.radio_value(&mut self.overwrite, Overwrite::Ask, tr("覆寫已存在的檔案-先詢問", "Overwrite existing files - ask first"));
            ui.radio_value(&mut self.overwrite, Overwrite::Overwrite, tr("覆寫已存在的檔案", "Overwrite existing files"));
            ui.radio_value(&mut self.overwrite, Overwrite::Skip, tr("略過已存在的檔案", "Skip existing files"));
        });
        ui.add_space(6.0);
        theme::group(ui, tr("其他", "Miscellaneous"), |ui| {
            let r = ui.checkbox(&mut self.make_sub, tr("先建立資料夾再解壓縮至裡面", "Create a folder first and extract into it"));
            // 滑鼠移上去時說明實際的資料夾名稱
            if self.archives.len() == 1 {
                r.on_hover_text(trf!(
                    "建立「{}」資料夾，檔案解壓縮到裡面",
                    "Creates the folder \"{}\" and extracts the files into it",
                    Self::stem(&self.archives[0])
                ));
            } else {
                r.on_hover_text(tr("每個壓縮檔各自建立同名資料夾", "Each archive gets its own folder with the same name"));
            }
        });
        ui.add_space(6.0);
        theme::group(ui, tr("壓縮檔", "Archive"), |ui| {
            if self.archives.len() == 1 {
                ui.add(egui::Label::new(ops::file_name(&self.archives[0])).truncate());
            } else {
                ui.label(trf!("{} 個壓縮檔", "{} archives", self.archives.len()));
            }
            if !self.selection.items.is_empty() {
                ui.label(RichText::new(trf!("只解壓縮選取的 {} 個項目", "Only the {} selected items", self.selection.items.len())).color(TEXT_WEAK));
            }
        });
        if let Some(e) = &self.error {
            ui.add_space(4.0);
            ui.label(RichText::new(e).color(egui::Color32::from_rgb(200, 40, 40)));
        }
        ui.add_space(8.0);
        match theme::dialog_buttons(ui, &[tr("確定", "OK"), tr("取消", "Cancel")]) {
            Some(0) => {
                if self.dest_text.trim().is_empty() {
                    self.error = Some(tr("請輸入目的地路徑", "Enter a destination path").into());
                } else {
                    result = DlgResult::Ok(Op::Extract {
                        jobs: self.jobs(),
                        selection: self.selection.clone(),
                        overwrite: self.overwrite,
                    });
                }
            }
            Some(_) => result = DlgResult::Cancel,
            None => {}
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            result = DlgResult::Cancel;
        }
        result
    }
}

// ---------------------------------------------------------------------------
// 尋找
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct FindHit {
    pub name: String,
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

#[derive(Default)]
pub struct FindDlg {
    pub pattern: String,
    pub in_archive: bool,
    pub hits: Arc<Mutex<Vec<FindHit>>>,
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    selected: Option<usize>,
    status: String,
    was_running: bool,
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
                    let sep = std::path::MAIN_SEPARATOR;
                    v.push(FindHit {
                        name,
                        location: if loc.is_empty() {
                            arc_name.clone()
                        } else {
                            format!("{arc_name}{sep}{}", loc.replace('/', std::path::MAIN_SEPARATOR_STR))
                        },
                        is_dir: e.is_dir,
                        size: e.size,
                        modified: e.modified,
                        path: None,
                        entry: Some(e.path.clone()),
                    });
                }
            }
            self.status = trf!("找到 {} 個項目", "{} items found", v.len());
            *self.hits.lock().unwrap() = v;
            return;
        }
        let (hits, running, cancel) = (self.hits.clone(), self.running.clone(), self.cancel.clone());
        running.store(true, Ordering::Relaxed);
        self.status = tr("搜尋中…", "Searching…").into();
        self.was_running = true;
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
                        modified: meta.and_then(|m| m.modified().ok()).and_then(crate::archive::system_time_to_naive),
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
        theme::group(ui, tr("搜尋條件", "Search"), |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("檔案名稱：", "File name:"));
                let r = ui.add(field(&mut self.pattern).hint_text(tr("例如 *.txt 或 報告", "e.g. *.txt or report")).desired_width(300.0));
                let go = ui.button(tr("開始尋找", "Find")).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if ui.add_enabled(self.running.load(Ordering::Relaxed), egui::Button::new(tr("停止", "Stop"))).clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                }
                if go {
                    let arc = if self.in_archive { archive.clone() } else { None };
                    self.start(base.to_path_buf(), arc);
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("搜尋範圍：", "Look in:"));
                ui.radio_value(&mut self.in_archive, false, tr("目前資料夾和子資料夾", "Current folder and subfolders"));
                ui.add_enabled_ui(has_archive, |ui| {
                    ui.radio_value(&mut self.in_archive, true, tr("開啟中的壓縮檔", "Open archive"));
                });
            });
            ui.label(RichText::new(if self.in_archive { tr("在壓縮檔內容中搜尋", "Search inside the archive").to_string() } else { base.display().to_string() }).color(TEXT_WEAK));
        });
        let hits = self.hits.lock().unwrap().clone();
        if self.running.load(Ordering::Relaxed) {
            self.status = trf!("搜尋中…已找到 {} 個", "Searching… {} found", hits.len());
            self.was_running = true;
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        } else if self.was_running {
            self.was_running = false;
            let limit = if hits.len() >= 10_000 { tr("（已達上限）", " (limit reached)") } else { "" };
            self.status = trf!("找到 {} 個項目{limit}", "{} items found{limit}", hits.len());
        }
        ui.add_space(4.0);
        let avail = ui.available_height() - 44.0;
        theme::list_frame().show(ui, |ui| {
            ui.set_height(avail.max(120.0));
            use egui_extras::{Column, TableBuilder};
            TableBuilder::new(ui)
                .id_salt("find-table")
                .striped(false)
                .resizable(true)
                .sense(Sense::click())
                .auto_shrink([false, false])
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(200.0).at_least(80.0).clip(true))
                .column(Column::initial(280.0).at_least(80.0).clip(true))
                .column(Column::initial(80.0))
                .column(Column::remainder().at_least(110.0))
                .header(24.0, |mut h| {
                    for t in [tr("名稱", "Name"), tr("位置", "Location"), tr("大小", "Size"), tr("修改日期", "Modified")] {
                        h.col(|ui| {
                            let rect = ui.max_rect();
                            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::BORDER));
                            ui.label(RichText::new(t).color(theme::HEADER_TEXT));
                        });
                    }
                })
                .body(|body| {
                    body.rows(22.0, hits.len(), |mut row| {
                        let i = row.index();
                        let h = &hits[i];
                        row.set_selected(self.selected == Some(i));
                        row.col(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            icons::paint(ui.painter(), r, if h.is_dir { Icon::Folder } else { Icon::File });
                            ui.add(egui::Label::new(&h.name).selectable(false).truncate());
                        });
                        row.col(|ui| {
                            ui.add(egui::Label::new(RichText::new(&h.location).color(TEXT_WEAK)).selectable(false).truncate());
                        });
                        row.col(|ui| {
                            if !h.is_dir {
                                ui.add(egui::Label::new(platform::format_size(h.size)).selectable(false));
                            }
                        });
                        row.col(|ui| {
                            ui.add(egui::Label::new(RichText::new(platform::format_time(h.modified)).color(TEXT_WEAK)).selectable(false));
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
            ui.label(RichText::new(trf!("{}　連按兩下結果可跳到該位置", "{}   Double-click a result to go to it", self.status)).color(TEXT_WEAK));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(tr("關閉", "Close")).min_size(vec2(88.0, 26.0))).clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                    action = FindAction::Close;
                }
            });
        });
        action
    }
}
