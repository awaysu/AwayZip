//! 外觀：淺藍色系扁平風格。不用漸層與陰影（只有對話框和提示訊息有柔和陰影），
//! 靠 1px 細框和 6–8px 圓角分區。

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, Rect, Sense, Shadow, Stroke, TextStyle, Vec2, vec2};

use crate::icons::{self, Icon};

/// 視窗底色
pub const CHROME: Color32 = Color32::from_rgb(0xee, 0xf5, 0xff);
/// 工具列與狀態列
pub const BAR: Color32 = Color32::from_rgb(0xdc, 0xeb, 0xff);
/// 內容區
pub const WHITE: Color32 = Color32::WHITE;
/// 框線
pub const BORDER: Color32 = Color32::from_rgb(0xb9, 0xd2, 0xee);
/// 輸入框等較明顯的框線
pub const BORDER_DARK: Color32 = Color32::from_rgb(0x9c, 0xbe, 0xe4);
/// 文字（深藍黑）
pub const TEXT: Color32 = Color32::from_rgb(0x16, 0x32, 0x4a);
/// 次要文字
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0x4f, 0x6f, 0x89);
pub const HEADER_TEXT: Color32 = TEXT_WEAK;
/// 停用
pub const DISABLED: Color32 = Color32::from_rgb(0xa6, 0xb6, 0xc5);
pub const HOVER: Color32 = Color32::from_rgb(0xe4, 0xf0, 0xfe);
pub const HOVER_BORDER: Color32 = Color32::from_rgb(0xa8, 0xca, 0xf0);
pub const SELECTED: Color32 = Color32::from_rgb(0xcf, 0xe3, 0xfb);
pub const SELECTED_BORDER: Color32 = ACCENT;
/// 強調藍
pub const ACCENT: Color32 = Color32::from_rgb(0x5b, 0x9f, 0xe5);
/// 強調藍的深色（按下時的外框）
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x3d, 0x82, 0xc9);
/// 警告（橘褐）
pub const WARN: Color32 = Color32::from_rgb(0xb4, 0x53, 0x09);
/// 危險／執行中（紅）
pub const DANGER: Color32 = Color32::from_rgb(0xe4, 0x54, 0x68);

/// 對話框和提示訊息的柔和陰影
pub const SOFT_SHADOW: Shadow = Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha(30) };

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        s.visuals = egui::Visuals::light();
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.panel_fill = CHROME;
        v.window_fill = CHROME;
        v.extreme_bg_color = WHITE;
        v.faint_bg_color = Color32::from_rgb(0xf6, 0xfa, 0xff);
        v.override_text_color = None;
        v.weak_text_color = Some(TEXT_WEAK);
        v.warn_fg_color = WARN;
        v.error_fg_color = DANGER;
        v.selection.bg_fill = SELECTED;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.hyperlink_color = ACCENT_DARK;
        v.window_corner_radius = CornerRadius::same(8);
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_shadow = SOFT_SHADOW;
        v.popup_shadow = Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(26) };
        v.menu_corner_radius = CornerRadius::same(6);
        v.table.striped = false;
        v.table.header_fill = WHITE;
        v.table.hovered_row_fill = Some(HOVER);
        v.table.selected_row_fill = Some(SELECTED);
        v.table.outer_stroke = Stroke::NONE;
        v.table.column_stroke = Stroke::NONE;

        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.bg_fill = CHROME;
        w.noninteractive.weak_bg_fill = CHROME;
        w.noninteractive.corner_radius = CornerRadius::same(6);

        w.inactive.weak_bg_fill = WHITE;
        w.inactive.bg_fill = WHITE;
        w.inactive.bg_stroke = Stroke::new(1.0, BORDER_DARK);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = CornerRadius::same(6);

        w.hovered.weak_bg_fill = HOVER;
        w.hovered.bg_fill = HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.corner_radius = CornerRadius::same(6);
        w.hovered.expansion = 0.0;

        w.active.weak_bg_fill = SELECTED;
        w.active.bg_fill = SELECTED;
        w.active.bg_stroke = Stroke::new(1.0, ACCENT_DARK);
        w.active.fg_stroke = Stroke::new(1.0, TEXT);
        w.active.corner_radius = CornerRadius::same(6);
        w.active.expansion = 0.0;

        w.open.weak_bg_fill = SELECTED;
        w.open.bg_fill = SELECTED;
        w.open.bg_stroke = Stroke::new(1.0, ACCENT);
        w.open.fg_stroke = Stroke::new(1.0, TEXT);
        w.open.corner_radius = CornerRadius::same(6);

        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 4.0);
        s.spacing.interact_size = vec2(40.0, 26.0);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.menu_margin = Margin::same(4);

        s.text_styles = [
            (TextStyle::Heading, FontId::new(17.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
    });
}

/// 工具列按鈕的固定大小
pub const TOOL_SIZE: Vec2 = vec2(64.0, 52.0);
/// 工具列圖示大小與線寬
const TOOL_ICON: f32 = 22.0;
const TOOL_STROKE: f32 = 2.4;

/// 工具列按鈕的狀態
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Normal,
    Disabled,
    /// 切換式按鈕的「開」
    On,
    /// 這個功能正在執行
    Running,
}

impl Tool {
    pub fn enabled(on: bool) -> Self {
        if on { Tool::Normal } else { Tool::Disabled }
    }
}

/// 工作列按鈕：固定 64×52，上面 22px 線框圖示、下面 12px 精簡文字（完整說明放滑鼠提示）。
pub fn tool_button(ui: &mut egui::Ui, icon: Icon, label: &str, state: Tool) -> egui::Response {
    let clickable = matches!(state, Tool::Normal | Tool::On);
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(TOOL_SIZE, sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let radius = 6.0;
        let pressed = clickable && resp.is_pointer_button_down_on();
        let (fill, stroke) = match state {
            Tool::Running => (Some(DANGER), Stroke::new(1.0, DANGER)),
            _ if pressed => (Some(SELECTED), Stroke::new(1.0, ACCENT_DARK)),
            Tool::On => (Some(SELECTED), Stroke::new(1.0, ACCENT)),
            Tool::Normal if resp.hovered() => (Some(HOVER), Stroke::new(1.0, HOVER_BORDER)),
            _ => (None, Stroke::NONE),
        };
        if let Some(fill) = fill {
            p.rect(rect, radius, fill, stroke, egui::StrokeKind::Inside);
        }
        let (icon_color, text_color) = match state {
            Tool::Running => (WHITE, WHITE),
            Tool::Disabled => (DISABLED, DISABLED),
            _ => (ACCENT_DARK, TEXT),
        };
        let icon_rect = Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 6.0 + TOOL_ICON / 2.0), Vec2::splat(TOOL_ICON));
        icons::paint_line(p, icon_rect, icon, icon_color, TOOL_STROKE);
        let font = FontId::proportional(12.0);
        let mut text = label.to_string();
        let max_w = rect.width() - 6.0;
        let mut galley = p.layout_no_wrap(text.clone(), font.clone(), text_color);
        while galley.size().x > max_w && text.chars().count() > 1 {
            text.pop();
            while text.ends_with(' ') {
                text.pop();
            }
            galley = p.layout_no_wrap(format!("{text}…"), font.clone(), text_color);
        }
        let pos = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.bottom() - galley.size().y - 4.0);
        p.galley(pos, galley, text_color);
    }
    resp
}

/// 工具列功能分組之間的細直線。
pub fn tool_separator(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, TOOL_SIZE.y), Sense::hover());
    ui.painter().vline(rect.center().x, rect.shrink2(vec2(0.0, 8.0)).y_range(), Stroke::new(1.0, BORDER));
    ui.add_space(4.0);
}

/// 位址列小按鈕的大小
pub const ICON_BUTTON: Vec2 = vec2(28.0, 26.0);

/// 小的圖示按鈕（位址列用）。
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, enabled: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(ICON_BUTTON, sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if enabled && resp.is_pointer_button_down_on() {
            p.rect(rect, 6.0, SELECTED, Stroke::new(1.0, SELECTED_BORDER), egui::StrokeKind::Inside);
        } else if enabled && resp.hovered() {
            p.rect(rect, 6.0, HOVER, Stroke::new(1.0, HOVER_BORDER), egui::StrokeKind::Inside);
        }
        let r = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        let color = if enabled { TEXT_WEAK } else { DISABLED };
        if !icons::paint_line(p, r, icon, color, 2.0) {
            icons::paint(p, r, icon);
        }
    }
    resp
}

/// 對話框底部靠右的按鈕列，回傳被按下的按鈕索引。第一個按鈕是預設按鈕（Enter）。
pub fn dialog_buttons(ui: &mut egui::Ui, labels: &[&str]) -> Option<usize> {
    let mut clicked = None;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (i, label) in labels.iter().enumerate().rev() {
                let b = if i == 0 { primary_button(label) } else { egui::Button::new(*label).min_size(vec2(88.0, 28.0)) };
                if ui.add(b).clicked() {
                    clicked = Some(i);
                }
            }
        });
    });
    clicked
}

/// 主要按鈕：強調藍底、白字。
pub fn primary_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(label.to_string()).color(WHITE))
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT_DARK))
        .min_size(vec2(88.0, 28.0))
}

/// 分組框（標題 + 外框）。
pub fn group<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.label(egui::RichText::new(title).color(HEADER_TEXT));
    egui::Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// 對話框內容：左邊大圖示、右邊文字。
pub fn message_body(ui: &mut egui::Ui, icon: Icon, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
        icons::paint(ui.painter(), r, icon);
        ui.add_space(6.0);
        ui.vertical(|ui| add(ui));
    });
}

/// 白底、細框的清單區域。
pub fn list_frame() -> egui::Frame {
    egui::Frame::new().fill(WHITE).stroke(Stroke::new(1.0, BORDER)).corner_radius(6).inner_margin(Margin::same(3))
}
