//! 程式自己畫的向量圖示，不需要圖檔。
//! 工具列與位址列用粗線條單色線框圖示（24×24 網格，類似 Lucide：圓角端點、圓角轉折）。

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

use crate::theme::{ACCENT, DANGER, TEXT_WEAK, WARN};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Folder,
    File,
    Archive,
    Up,
    Refresh,
    Close,
    Compress,
    Extract,
    Test,
    Delete,
    Find,
    Info,
    Question,
    Warning,
    Error,
    Lock,
    Settings,
    Desktop,
    Downloads,
    /// 程式圖示（assets/app.png）
    App,
    ShowAll,
}

/// 程式圖示用 PNG（嵌在執行檔裡），其他圖示都用程式畫。
fn png_for(icon: Icon) -> Option<&'static [u8]> {
    Some(match icon {
        Icon::App => include_bytes!("../assets/app.png"),
        _ => return None,
    })
}

/// PNG 轉成貼圖，第一次用到時載入並快取在 egui 的 Context 裡。
fn texture(ctx: &eframe::egui::Context, icon: Icon, bytes: &[u8]) -> Option<eframe::egui::TextureHandle> {
    use eframe::egui::{ColorImage, Id, TextureFilter, TextureOptions};
    let id = Id::NULL.with(("awayzip-icon", format!("{icon:?}")));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<eframe::egui::TextureHandle>>(id)) {
        return t;
    }
    let tex = eframe::icon_data::from_png_bytes(bytes).ok().map(|img| {
        let color = ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.rgba);
        let opts = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
        ctx.load_texture(format!("icon-{icon:?}"), color, opts)
    });
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// 0..1 的相對座標轉成實際位置。
struct Box2 {
    r: Rect,
}

impl Box2 {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.r.left() + x * self.r.width(), self.r.top() + y * self.r.height())
    }
    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(self.p(x0, y0), self.p(x1, y1))
    }
    fn s(&self, v: f32) -> f32 {
        v * self.r.width()
    }
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon) {
    if let Some(bytes) = png_for(icon)
        && let Some(tex) = texture(p.ctx(), icon, bytes)
    {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(tex.id(), rect, uv, Color32::WHITE);
        return;
    }
    if paint_line(p, rect, icon, line_color(icon), line_width(rect)) {
        return;
    }
    let b = Box2 { r: rect };
    match icon {
        Icon::Folder => folder(p, &b),
        Icon::File => file(p, &b),
        Icon::Archive | Icon::App => archive(p, &b),
        Icon::Info => circle_glyph(p, &b, ACCENT, "i"),
        Icon::Question => circle_glyph(p, &b, ACCENT, "?"),
        Icon::Error => badge(p, &b, DANGER, Badge::Cross),
        Icon::Warning => warning(p, &b),
        Icon::Lock => lock(p, &b),
        _ => {}
    }
}

fn folder(p: &Painter, b: &Box2) {
    let dark = rgb(214, 160, 46);
    p.rect(b.rect(0.06, 0.17, 0.46, 0.34), 1.5, rgb(232, 178, 58), Stroke::new(1.0, dark), StrokeKind::Inside);
    p.rect(b.rect(0.06, 0.26, 0.94, 0.86), 1.5, rgb(240, 196, 80), Stroke::new(1.0, dark), StrokeKind::Inside);
    p.rect(b.rect(0.06, 0.38, 0.94, 0.86), 1.5, rgb(252, 218, 116), Stroke::new(1.0, dark), StrokeKind::Inside);
}

fn file(p: &Painter, b: &Box2) {
    let edge = rgb(140, 140, 140);
    let pts = vec![b.p(0.2, 0.06), b.p(0.62, 0.06), b.p(0.82, 0.26), b.p(0.82, 0.94), b.p(0.2, 0.94)];
    p.add(Shape::convex_polygon(pts, Color32::WHITE, Stroke::new(1.0, edge)));
    p.add(Shape::convex_polygon(
        vec![b.p(0.62, 0.06), b.p(0.82, 0.26), b.p(0.62, 0.26)],
        rgb(232, 232, 232),
        Stroke::new(1.0, edge),
    ));
    if b.r.width() >= 20.0 {
        for y in [0.44, 0.56, 0.68, 0.8] {
            p.line_segment([b.p(0.32, y), b.p(0.7, y)], Stroke::new(1.0, rgb(190, 190, 190)));
        }
    }
}



/// 壓縮檔：藍色盒子加拉鍊。
fn archive(p: &Painter, b: &Box2) {
    let body = b.rect(0.14, 0.1, 0.86, 0.92);
    p.rect(body, b.s(0.08), rgb(120, 172, 232), Stroke::new(1.0, rgb(61, 130, 201)), StrokeKind::Inside);
    p.rect_filled(b.rect(0.16, 0.12, 0.84, 0.32), b.s(0.06), rgb(168, 203, 242));
    // 拉鍊齒
    let n = 6;
    for i in 0..n {
        let y0 = 0.14 + i as f32 * 0.075;
        let (x0, x1) = if i % 2 == 0 { (0.44, 0.52) } else { (0.48, 0.56) };
        p.rect_filled(b.rect(x0, y0, x1, y0 + 0.055), 0.0, if i % 2 == 0 { rgb(248, 251, 255) } else { rgb(220, 235, 255) });
    }
    // 拉頭
    p.rect(b.rect(0.4, 0.6, 0.6, 0.8), b.s(0.04), rgb(22, 50, 74), Stroke::new(1.0, rgb(22, 50, 74)), StrokeKind::Inside);
    p.rect_filled(b.rect(0.46, 0.66, 0.54, 0.74), 0.0, rgb(185, 210, 238));
}





enum Badge {
    Cross,
}

fn badge(p: &Painter, b: &Box2, color: Color32, kind: Badge) {
    let c = b.p(0.5, 0.5);
    p.circle(c, b.s(0.46), color, Stroke::new(1.0, Color32::WHITE));
    let s = Stroke::new(b.s(0.12), Color32::WHITE);
    match kind {
        Badge::Cross => {
            p.line_segment([b.p(0.32, 0.32), b.p(0.68, 0.68)], s);
            p.line_segment([b.p(0.68, 0.32), b.p(0.32, 0.68)], s);
        }
    }
}



fn circle_glyph(p: &Painter, b: &Box2, color: Color32, glyph: &str) {
    p.circle(b.p(0.5, 0.5), b.s(0.44), color, Stroke::new(1.0, color.gamma_multiply(0.7)));
    p.text(b.p(0.5, 0.52), Align2::CENTER_CENTER, glyph, FontId::proportional(b.s(0.62)), Color32::WHITE);
}

fn warning(p: &Painter, b: &Box2) {
    p.add(Shape::convex_polygon(
        vec![b.p(0.5, 0.06), b.p(0.96, 0.9), b.p(0.04, 0.9)],
        WARN,
        Stroke::new(1.0, WARN),
    ));
    p.text(b.p(0.5, 0.6), Align2::CENTER_CENTER, "!", FontId::proportional(b.s(0.56)), Color32::WHITE);
}

fn lock(p: &Painter, b: &Box2) {
    let c = rgb(200, 150, 30);
    p.circle_stroke(b.p(0.5, 0.36), b.s(0.2), Stroke::new(b.s(0.1), rgb(120, 120, 130)));
    p.rect(b.rect(0.2, 0.42, 0.8, 0.92), b.s(0.06), c, Stroke::new(1.0, rgb(150, 105, 10)), StrokeKind::Inside);
    p.circle_filled(b.p(0.5, 0.62), b.s(0.07), rgb(90, 60, 0));
    p.rect_filled(b.rect(0.47, 0.64, 0.53, 0.8), 0.0, rgb(90, 60, 0));
}



/// 視窗圖示（與壓縮檔圖示相同的設計），以點陣方式產生。
pub fn app_icon_rgba(n: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; n * n * 4];
    let f = n as f32;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = ((x as f32 + 0.5) / f, (y as f32 + 0.5) / f);
            let i = (y * n + x) * 4;
            if !(0.14..0.86).contains(&fx) || !(0.1..0.92).contains(&fy) {
                continue;
            }
            // 圓角
            let corner = |cx: f32, cy: f32| ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() > 0.08;
            if (fx < 0.22 && fy < 0.18 && corner(0.22, 0.18))
                || (fx > 0.78 && fy < 0.18 && corner(0.78, 0.18))
                || (fx < 0.22 && fy > 0.84 && corner(0.22, 0.84))
                || (fx > 0.78 && fy > 0.84 && corner(0.78, 0.84))
            {
                continue;
            }
            let mut c = if fy < 0.32 { [118, 160, 240] } else { [74, 128, 226] };
            if fx < 0.16 || fx > 0.84 || fy < 0.12 || fy > 0.9 {
                c = [44, 88, 176];
            }
            if fy < 0.59 && (0.14..0.59).contains(&fy) {
                let k = ((fy - 0.14) / 0.075) as i32;
                let (x0, x1) = if k % 2 == 0 { (0.44, 0.52) } else { (0.48, 0.56) };
                if (x0..x1).contains(&fx) {
                    c = if k % 2 == 0 { [236, 242, 255] } else { [205, 218, 245] };
                }
            }
            if (0.4..0.6).contains(&fx) && (0.6..0.8).contains(&fy) {
                c = if (0.46..0.54).contains(&fx) && (0.66..0.74).contains(&fy) { [150, 170, 210] } else { [48, 64, 104] };
            }
            rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    rgba
}

// ---------------------------------------------------------------------------
// 線框圖示
// ---------------------------------------------------------------------------

/// 線框圖示預設的顏色：工具列的功能圖示用強調藍，位址列的小按鈕用次要文字色。
fn line_color(icon: Icon) -> Color32 {
    match icon {
        Icon::Up | Icon::Refresh | Icon::Close | Icon::Desktop | Icon::Downloads => TEXT_WEAK,
        _ => ACCENT,
    }
}

/// 依圖示大小決定線寬：22px 為 2.4。
pub fn line_width(rect: Rect) -> f32 {
    (rect.width() * 2.4 / 22.0).clamp(1.6, 3.2)
}

/// 24×24 網格座標的畫筆。
struct Pen<'a> {
    p: &'a Painter,
    o: Pos2,
    k: f32,
    s: Stroke,
}

impl Pen<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.o.x + x * self.k, self.o.y + y * self.k)
    }
    /// 圓角端點／轉折：在每個頂點補一個圓。
    fn dots(&self, pts: &[Pos2]) {
        for &q in pts {
            self.p.circle_filled(q, self.s.width / 2.0, self.s.color);
        }
    }
    fn path(&self, pts: Vec<Pos2>, closed: bool) {
        self.dots(&pts);
        if closed {
            self.p.add(Shape::closed_line(pts, self.s));
        } else {
            self.p.add(Shape::line(pts, self.s));
        }
    }
    fn line(&self, pts: &[(f32, f32)]) {
        self.path(pts.iter().map(|&(x, y)| self.pt(x, y)).collect(), false);
    }
    /// 折線，轉角以半徑 r 修圓。
    fn rounded(&self, pts: &[(f32, f32)], r: f32, closed: bool) {
        let n = pts.len();
        let mut out = Vec::new();
        for i in 0..n {
            let cur = vec2(pts[i].0, pts[i].1);
            let is_end = !closed && (i == 0 || i == n - 1);
            if is_end || r <= 0.0 {
                out.push(self.pt(cur.x, cur.y));
                continue;
            }
            let prev = vec2(pts[(i + n - 1) % n].0, pts[(i + n - 1) % n].1);
            let next = vec2(pts[(i + 1) % n].0, pts[(i + 1) % n].1);
            let (a, b) = (prev - cur, next - cur);
            let ra = r.min(a.length() / 2.0);
            let rb = r.min(b.length() / 2.0);
            let p0 = cur + a.normalized() * ra;
            let p1 = cur + b.normalized() * rb;
            for j in 0..=6 {
                let t = j as f32 / 6.0;
                let q = p0 * (1.0 - t) * (1.0 - t) + cur * 2.0 * (1.0 - t) * t + p1 * t * t;
                out.push(self.pt(q.x, q.y));
            }
        }
        self.path(out, closed);
    }
    fn circle(&self, cx: f32, cy: f32, r: f32) {
        self.p.circle_stroke(self.pt(cx, cy), r * self.k, self.s);
    }
    fn dot(&self, cx: f32, cy: f32) {
        self.p.circle_filled(self.pt(cx, cy), self.s.width * 0.62, self.s.color);
    }
    /// 圓弧，角度以度為單位（0 度在右邊，順時針為正）。
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
        let n = 24;
        let pts = (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                self.pt(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect::<Vec<_>>();
        self.dots(&[pts[0], pts[n]]);
        self.p.add(Shape::line(pts, self.s));
    }
    /// 二次貝茲曲線的取樣點（不含起點）。
    fn quad(out: &mut Vec<(f32, f32)>, p0: (f32, f32), c: (f32, f32), p1: (f32, f32)) {
        for j in 1..=10 {
            let t = j as f32 / 10.0;
            let u = 1.0 - t;
            out.push((u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0, u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1));
        }
    }
}

/// 畫單色線框圖示；這個圖示沒有線框版本時回傳 false。
pub fn paint_line(p: &Painter, rect: Rect, icon: Icon, color: Color32, width: f32) -> bool {
    let side = rect.width().min(rect.height());
    let o = rect.center() - vec2(side, side) / 2.0;
    let g = Pen { p, o, k: side / 24.0, s: Stroke::new(width, color) };
    match icon {
        // 壓縮：立體紙箱（和程式圖示同一個造型）
        Icon::Compress => {
            g.rounded(&[(12.0, 2.5), (20.5, 7.0), (20.5, 17.0), (12.0, 21.5), (3.5, 17.0), (3.5, 7.0)], 1.2, true);
            g.line(&[(3.8, 7.2), (12.0, 11.6), (20.2, 7.2)]);
            g.line(&[(12.0, 11.6), (12.0, 21.2)]);
            g.line(&[(7.8, 4.8), (16.2, 9.3)]);
        }
        // 解壓縮：資料夾加向下箭頭
        Icon::Extract => {
            g.rounded(&[(2.5, 20.0), (2.5, 4.0), (9.5, 4.0), (11.5, 6.8), (21.5, 6.8), (21.5, 20.0)], 2.0, true);
            g.line(&[(12.0, 10.0), (12.0, 16.5)]);
            g.line(&[(9.0, 13.5), (12.0, 16.5), (15.0, 13.5)]);
        }
        // 測試：盾牌加勾
        Icon::Test => {
            let mut pts = vec![(12.0, 2.5), (20.0, 5.5), (20.0, 12.0)];
            Pen::quad(&mut pts, (20.0, 12.0), (20.0, 18.8), (12.0, 21.5));
            Pen::quad(&mut pts, (12.0, 21.5), (4.0, 18.8), (4.0, 12.0));
            pts.push((4.0, 5.5));
            g.rounded(&pts, 0.8, true);
            g.line(&[(8.6, 12.2), (11.0, 14.6), (15.6, 10.0)]);
        }
        // 刪除：垃圾桶
        Icon::Delete => {
            g.line(&[(3.0, 6.0), (21.0, 6.0)]);
            g.rounded(&[(5.5, 6.0), (5.5, 21.0), (18.5, 21.0), (18.5, 6.0)], 2.0, false);
            g.rounded(&[(8.5, 6.0), (8.5, 2.8), (15.5, 2.8), (15.5, 6.0)], 1.5, false);
            g.line(&[(10.0, 10.5), (10.0, 17.0)]);
            g.line(&[(14.0, 10.5), (14.0, 17.0)]);
        }
        // 尋找：放大鏡
        Icon::Find => {
            g.circle(10.5, 10.5, 7.0);
            g.line(&[(15.6, 15.6), (21.0, 21.0)]);
        }
        // 顯示全部檔案：眼睛
        Icon::ShowAll => {
            // 兩端略尖的橢圓
            let pts: Vec<(f32, f32)> = (0..48)
                .map(|i| {
                    let t = i as f32 / 48.0 * std::f32::consts::TAU;
                    (12.0 + 10.0 * t.cos(), 12.0 + 7.0 * t.sin() * (1.0 - 0.3 * t.cos().powi(2)))
                })
                .collect();
            g.rounded(&pts, 0.0, true);
            g.circle(12.0, 12.0, 2.7);
        }
        // 設定：齒輪
        Icon::Settings => {
            let mut pts = Vec::new();
            let teeth = 8;
            for i in 0..teeth {
                let a = i as f32 * 360.0 / teeth as f32 - 90.0;
                for (da, r) in [(-12.0, 7.6), (-7.0, 10.2), (7.0, 10.2), (12.0, 7.6)] {
                    let t = (a + da as f32).to_radians();
                    pts.push((12.0 + r * t.cos(), 12.0 + r * t.sin()));
                }
            }
            g.rounded(&pts, 0.9, true);
            g.circle(12.0, 12.0, 3.0);
        }
        // 關於：圓圈 i
        Icon::Info => {
            g.circle(12.0, 12.0, 9.8);
            g.line(&[(12.0, 11.6), (12.0, 16.8)]);
            g.dot(12.0, 7.3);
        }
        Icon::Up => {
            g.line(&[(12.0, 20.0), (12.0, 4.5)]);
            g.line(&[(5.0, 11.5), (12.0, 4.5), (19.0, 11.5)]);
        }
        Icon::Refresh => {
            g.arc(12.0, 12.0, 8.5, 10.0, -140.0);
            g.line(&[(4.0, 2.8), (4.0, 7.6), (8.8, 7.6)]);
            g.arc(12.0, 12.0, 8.5, 190.0, 40.0);
            g.line(&[(20.0, 21.2), (20.0, 16.4), (15.2, 16.4)]);
        }
        Icon::Close => {
            g.line(&[(6.0, 6.0), (18.0, 18.0)]);
            g.line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Desktop => {
            g.rounded(&[(2.5, 3.5), (21.5, 3.5), (21.5, 16.5), (2.5, 16.5)], 2.0, true);
            g.line(&[(12.0, 16.5), (12.0, 20.5)]);
            g.line(&[(8.0, 20.5), (16.0, 20.5)]);
        }
        Icon::Downloads => {
            g.line(&[(12.0, 3.0), (12.0, 15.0)]);
            g.line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]);
            g.rounded(&[(3.0, 15.0), (3.0, 21.0), (21.0, 21.0), (21.0, 15.0)], 2.0, false);
        }
        _ => return false,
    }
    true
}
