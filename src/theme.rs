//! 外觀：傳統 Windows 桌面程式風格的配色、字型大小與共用元件。

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, Rect, Sense, Stroke, TextStyle, Vec2, vec2};

use crate::icons::{self, Icon};

pub const CHROME: Color32 = Color32::from_rgb(240, 240, 240);
pub const WHITE: Color32 = Color32::WHITE;
pub const BORDER: Color32 = Color32::from_rgb(214, 214, 214);
pub const BORDER_DARK: Color32 = Color32::from_rgb(173, 173, 173);
pub const TEXT: Color32 = Color32::from_rgb(28, 28, 28);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(110, 110, 110);
pub const HEADER_TEXT: Color32 = Color32::from_rgb(76, 96, 122);
pub const HOVER: Color32 = Color32::from_rgb(229, 243, 255);
pub const HOVER_BORDER: Color32 = Color32::from_rgb(204, 232, 255);
pub const SELECTED: Color32 = Color32::from_rgb(204, 232, 255);
pub const SELECTED_BORDER: Color32 = Color32::from_rgb(153, 209, 255);
pub const ACCENT: Color32 = Color32::from_rgb(0, 120, 215);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        s.visuals = egui::Visuals::light();
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.panel_fill = CHROME;
        v.window_fill = CHROME;
        v.extreme_bg_color = WHITE;
        v.faint_bg_color = Color32::from_rgb(248, 248, 248);
        v.override_text_color = None;
        v.selection.bg_fill = SELECTED;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.hyperlink_color = ACCENT;
        v.window_corner_radius = CornerRadius::same(6);
        v.window_stroke = Stroke::new(1.0, Color32::from_rgb(150, 150, 150));
        v.menu_corner_radius = CornerRadius::same(4);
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
        w.noninteractive.corner_radius = CornerRadius::same(3);

        w.inactive.weak_bg_fill = Color32::from_rgb(253, 253, 253);
        w.inactive.bg_fill = Color32::from_rgb(253, 253, 253);
        w.inactive.bg_stroke = Stroke::new(1.0, BORDER_DARK);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = CornerRadius::same(3);

        w.hovered.weak_bg_fill = Color32::from_rgb(229, 241, 251);
        w.hovered.bg_fill = Color32::from_rgb(229, 241, 251);
        w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.corner_radius = CornerRadius::same(3);
        w.hovered.expansion = 0.0;

        w.active.weak_bg_fill = Color32::from_rgb(204, 228, 247);
        w.active.bg_fill = Color32::from_rgb(204, 228, 247);
        w.active.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0, 84, 153));
        w.active.fg_stroke = Stroke::new(1.0, TEXT);
        w.active.corner_radius = CornerRadius::same(3);
        w.active.expansion = 0.0;

        w.open.weak_bg_fill = Color32::from_rgb(204, 228, 247);
        w.open.bg_stroke = Stroke::new(1.0, ACCENT);
        w.open.corner_radius = CornerRadius::same(3);

        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 3.0);
        s.spacing.interact_size = vec2(40.0, 24.0);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.menu_margin = Margin::same(4);

        s.text_styles = [
            (TextStyle::Heading, FontId::new(17.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
    });
}

/// 工作列的大按鈕：上面圖示、下面文字。
pub fn tool_button(ui: &mut egui::Ui, icon: Icon, label: &str, enabled: bool) -> egui::Response {
    tool_button_ex(ui, icon, label, enabled, false)
}

/// 切換式的工作列按鈕：開啟時維持按下的樣子。
pub fn tool_toggle(ui: &mut egui::Ui, icon: Icon, label: &str, on: bool) -> egui::Response {
    tool_button_ex(ui, icon, label, true, on)
}

fn tool_button_ex(ui: &mut egui::Ui, icon: Icon, label: &str, enabled: bool, on: bool) -> egui::Response {
    let font = FontId::proportional(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, TEXT);
    let size = vec2(galley.size().x.max(40.0) + 18.0, 62.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if enabled && (on || resp.is_pointer_button_down_on()) {
            p.rect(rect, 2.0, SELECTED, Stroke::new(1.0, SELECTED_BORDER), egui::StrokeKind::Inside);
        } else if enabled && resp.hovered() {
            p.rect(rect, 2.0, HOVER, Stroke::new(1.0, HOVER_BORDER), egui::StrokeKind::Inside);
        }
        let icon_rect = Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 21.0), Vec2::splat(32.0));
        icons::paint(p, icon_rect, icon);
        let color = if enabled { TEXT } else { TEXT_WEAK };
        let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(12.5), color);
        let pos = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.bottom() - galley.size().y - 5.0);
        p.galley(pos, galley, color);
        if !enabled {
            p.rect_filled(icon_rect, 0.0, Color32::from_rgba_unmultiplied(240, 240, 240, 150));
        }
    }
    resp
}

/// 小的圖示按鈕（位址列用）。
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, enabled: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if enabled && resp.is_pointer_button_down_on() {
            p.rect(rect, 2.0, SELECTED, Stroke::new(1.0, SELECTED_BORDER), egui::StrokeKind::Inside);
        } else if enabled && resp.hovered() {
            p.rect(rect, 2.0, HOVER, Stroke::new(1.0, HOVER_BORDER), egui::StrokeKind::Inside);
        }
        let r = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        icons::paint(p, r, icon);
        if !enabled {
            p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(240, 240, 240, 170));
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
                let mut b = egui::Button::new(*label).min_size(vec2(88.0, 26.0));
                if i == 0 {
                    b = b.stroke(Stroke::new(1.5, ACCENT));
                }
                if ui.add(b).clicked() {
                    clicked = Some(i);
                }
            }
        });
    });
    clicked
}

/// 分組框（標題 + 外框）。
pub fn group<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.label(egui::RichText::new(title).color(HEADER_TEXT));
    egui::Frame::new()
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(3)
        .inner_margin(Margin::symmetric(10, 8))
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
    egui::Frame::new().fill(WHITE).stroke(Stroke::new(1.0, BORDER)).inner_margin(Margin::same(1))
}
