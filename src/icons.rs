//! 程式自己畫的向量圖示，不需要圖檔。

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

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

/// 使用者提供的 PNG 圖示（嵌在執行檔裡）。沒有對應 PNG 的圖示用程式畫。
fn png_for(icon: Icon) -> Option<&'static [u8]> {
    Some(match icon {
        Icon::Compress => include_bytes!("../assets/toolbar/compress.png"),
        Icon::Extract => include_bytes!("../assets/toolbar/extract.png"),
        Icon::Test => include_bytes!("../assets/toolbar/test.png"),
        Icon::Delete => include_bytes!("../assets/toolbar/delete.png"),
        Icon::Find => include_bytes!("../assets/toolbar/find.png"),
        Icon::Settings => include_bytes!("../assets/toolbar/settings.png"),
        Icon::Info => include_bytes!("../assets/toolbar/about.png"),
        Icon::App => include_bytes!("../assets/app.png"),
        Icon::ShowAll => include_bytes!("../assets/toolbar/showall.png"),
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
    /// 子區域
    fn sub(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Box2 {
        Box2 { r: self.rect(x0, y0, x1, y1) }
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
    let b = Box2 { r: rect };
    match icon {
        Icon::Folder => folder(p, &b),
        Icon::File => file(p, &b),
        Icon::Archive => archive(p, &b),
        Icon::Up => up(p, &b),
        Icon::Refresh => refresh(p, &b),
        Icon::Close => close(p, &b),
        Icon::Compress => {
            archive(p, &b.sub(0.02, 0.22, 0.72, 0.98));
            arrow_down(p, &b.sub(0.52, 0.0, 1.0, 0.55), rgb(46, 158, 68));
        }
        Icon::Extract => {
            archive(p, &b.sub(0.36, 0.0, 0.98, 0.6));
            folder(p, &b.sub(0.0, 0.34, 0.74, 1.0));
            arrow_down(p, &b.sub(0.36, 0.4, 0.74, 0.86), rgb(36, 110, 214));
        }
        Icon::Test => {
            archive(p, &b.sub(0.06, 0.02, 0.8, 0.86));
            badge(p, &b.sub(0.46, 0.46, 1.0, 1.0), rgb(46, 158, 68), Badge::Check);
        }
        Icon::Delete => trash(p, &b),
        Icon::Find => find(p, &b),
        Icon::Info => circle_glyph(p, &b, rgb(36, 110, 214), "i"),
        Icon::App | Icon::ShowAll => archive(p, &b),
        Icon::Question => circle_glyph(p, &b, GRAY, "?"),
        Icon::Error => badge(p, &b, rgb(210, 48, 48), Badge::Cross),
        Icon::Warning => warning(p, &b),
        Icon::Lock => lock(p, &b),
        Icon::Settings => gear(p, &b),
        Icon::Desktop => desktop(p, &b),
        Icon::Downloads => {
            folder_gray(p, &b.sub(0.0, 0.1, 1.0, 1.0));
            arrow_down(p, &b.sub(0.3, 0.0, 0.7, 0.72), rgb(70, 70, 70));
        }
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

/// 圖示的主色（灰階），和工作列圖示一致。
const GRAY: Color32 = Color32::from_rgb(104, 104, 104);

/// 灰色資料夾（位址列按鈕用；清單裡的資料夾維持黃色）。
fn folder_gray(p: &Painter, b: &Box2) {
    let dark = rgb(100, 100, 100);
    p.rect(b.rect(0.06, 0.17, 0.46, 0.34), 1.5, rgb(170, 170, 170), Stroke::new(1.0, dark), StrokeKind::Inside);
    p.rect(b.rect(0.06, 0.26, 0.94, 0.86), 1.5, rgb(190, 190, 190), Stroke::new(1.0, dark), StrokeKind::Inside);
    p.rect(b.rect(0.06, 0.38, 0.94, 0.86), 1.5, rgb(222, 222, 222), Stroke::new(1.0, dark), StrokeKind::Inside);
}

/// 壓縮檔：灰色盒子加拉鍊。
fn archive(p: &Painter, b: &Box2) {
    let body = b.rect(0.14, 0.1, 0.86, 0.92);
    p.rect(body, b.s(0.08), rgb(150, 150, 150), Stroke::new(1.0, rgb(96, 96, 96)), StrokeKind::Inside);
    p.rect_filled(b.rect(0.16, 0.12, 0.84, 0.32), b.s(0.06), rgb(190, 190, 190));
    // 拉鍊齒
    let n = 6;
    for i in 0..n {
        let y0 = 0.14 + i as f32 * 0.075;
        let (x0, x1) = if i % 2 == 0 { (0.44, 0.52) } else { (0.48, 0.56) };
        p.rect_filled(b.rect(x0, y0, x1, y0 + 0.055), 0.0, if i % 2 == 0 { rgb(248, 248, 248) } else { rgb(222, 222, 222) });
    }
    // 拉頭
    p.rect(b.rect(0.4, 0.6, 0.6, 0.8), b.s(0.04), rgb(68, 68, 68), Stroke::new(1.0, rgb(44, 44, 44)), StrokeKind::Inside);
    p.rect_filled(b.rect(0.46, 0.66, 0.54, 0.74), 0.0, rgb(196, 196, 196));
}

fn arrow_down(p: &Painter, b: &Box2, color: Color32) {
    let dark = color.gamma_multiply(0.75);
    let pts = vec![
        b.p(0.34, 0.05),
        b.p(0.66, 0.05),
        b.p(0.66, 0.5),
        b.p(0.9, 0.5),
        b.p(0.5, 0.95),
        b.p(0.1, 0.5),
        b.p(0.34, 0.5),
    ];
    // 非凸多邊形：分成兩塊畫
    p.add(Shape::convex_polygon(vec![pts[0], pts[1], pts[2], pts[6]], color, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![pts[3], pts[4], pts[5]], color, Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.0, dark)));
}

fn up(p: &Painter, b: &Box2) {
    let c = GRAY;
    p.add(Shape::convex_polygon(vec![b.p(0.5, 0.1), b.p(0.9, 0.55), b.p(0.1, 0.55)], c, Stroke::NONE));
    p.rect_filled(b.rect(0.36, 0.5, 0.64, 0.9), 0.0, c);
}

fn refresh(p: &Painter, b: &Box2) {
    let c = GRAY;
    let center = b.p(0.5, 0.52);
    let r = b.s(0.32);
    let pts: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = -0.6 + i as f32 / 24.0 * 4.9;
            center + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(b.s(0.12), c)));
    let tip = center + vec2((-0.6f32).cos(), (-0.6f32).sin()) * r;
    p.add(Shape::convex_polygon(
        vec![tip + vec2(-b.s(0.2), -b.s(0.08)), tip + vec2(b.s(0.12), -b.s(0.2)), tip + vec2(b.s(0.06), b.s(0.16))],
        c,
        Stroke::NONE,
    ));
}

fn close(p: &Painter, b: &Box2) {
    let s = Stroke::new(b.s(0.12), rgb(90, 90, 90));
    p.line_segment([b.p(0.22, 0.22), b.p(0.78, 0.78)], s);
    p.line_segment([b.p(0.78, 0.22), b.p(0.22, 0.78)], s);
}

enum Badge {
    Check,
    Cross,
}

fn badge(p: &Painter, b: &Box2, color: Color32, kind: Badge) {
    let c = b.p(0.5, 0.5);
    p.circle(c, b.s(0.46), color, Stroke::new(1.0, Color32::WHITE));
    let s = Stroke::new(b.s(0.12), Color32::WHITE);
    match kind {
        Badge::Check => {
            p.add(Shape::line(vec![b.p(0.27, 0.52), b.p(0.44, 0.68), b.p(0.74, 0.34)], s));
        }
        Badge::Cross => {
            p.line_segment([b.p(0.32, 0.32), b.p(0.68, 0.68)], s);
            p.line_segment([b.p(0.68, 0.32), b.p(0.32, 0.68)], s);
        }
    }
}

fn trash(p: &Painter, b: &Box2) {
    let edge = rgb(110, 120, 135);
    p.rect(b.rect(0.4, 0.06, 0.6, 0.16), 1.0, rgb(170, 178, 190), Stroke::new(1.0, edge), StrokeKind::Inside);
    p.rect(b.rect(0.16, 0.14, 0.84, 0.24), 1.5, rgb(170, 178, 190), Stroke::new(1.0, edge), StrokeKind::Inside);
    p.add(Shape::convex_polygon(
        vec![b.p(0.22, 0.26), b.p(0.78, 0.26), b.p(0.72, 0.94), b.p(0.28, 0.94)],
        rgb(206, 213, 222),
        Stroke::new(1.0, edge),
    ));
    for x in [0.38, 0.5, 0.62] {
        p.line_segment([b.p(x, 0.36), b.p(x, 0.84)], Stroke::new(b.s(0.05), edge));
    }
    badge(p, &b.sub(0.5, 0.5, 1.0, 1.0), rgb(210, 48, 48), Badge::Cross);
}

fn find(p: &Painter, b: &Box2) {
    p.line_segment([b.p(0.6, 0.6), b.p(0.9, 0.9)], Stroke::new(b.s(0.14), rgb(80, 80, 80)));
    p.circle(b.p(0.4, 0.4), b.s(0.28), rgb(222, 236, 255), Stroke::new(b.s(0.08), rgb(36, 110, 214)));
    p.line_segment([b.p(0.28, 0.32), b.p(0.36, 0.24)], Stroke::new(b.s(0.05), Color32::WHITE));
}

fn circle_glyph(p: &Painter, b: &Box2, color: Color32, glyph: &str) {
    p.circle(b.p(0.5, 0.5), b.s(0.44), color, Stroke::new(1.0, color.gamma_multiply(0.7)));
    p.text(b.p(0.5, 0.52), Align2::CENTER_CENTER, glyph, FontId::proportional(b.s(0.62)), Color32::WHITE);
}

fn warning(p: &Painter, b: &Box2) {
    p.add(Shape::convex_polygon(
        vec![b.p(0.5, 0.06), b.p(0.96, 0.9), b.p(0.04, 0.9)],
        rgb(250, 200, 40),
        Stroke::new(1.0, rgb(190, 140, 0)),
    ));
    p.text(b.p(0.5, 0.6), Align2::CENTER_CENTER, "!", FontId::proportional(b.s(0.56)), rgb(40, 40, 40));
}

fn lock(p: &Painter, b: &Box2) {
    let c = rgb(200, 150, 30);
    p.circle_stroke(b.p(0.5, 0.36), b.s(0.2), Stroke::new(b.s(0.1), rgb(120, 120, 130)));
    p.rect(b.rect(0.2, 0.42, 0.8, 0.92), b.s(0.06), c, Stroke::new(1.0, rgb(150, 105, 10)), StrokeKind::Inside);
    p.circle_filled(b.p(0.5, 0.62), b.s(0.07), rgb(90, 60, 0));
    p.rect_filled(b.rect(0.47, 0.64, 0.53, 0.8), 0.0, rgb(90, 60, 0));
}

fn gear(p: &Painter, b: &Box2) {
    let c = b.p(0.5, 0.5);
    let body = rgb(118, 128, 142);
    let edge = rgb(78, 86, 98);
    let teeth = 8;
    for i in 0..teeth {
        let a = i as f32 / teeth as f32 * std::f32::consts::TAU;
        let (dx, dy) = (a.cos(), a.sin());
        let (nx, ny) = (-dy, dx);
        let w = b.s(0.08);
        let (r0, r1) = (b.s(0.28), b.s(0.46));
        let pts = vec![
            c + vec2(dx * r0 + nx * w, dy * r0 + ny * w),
            c + vec2(dx * r1 + nx * w * 0.8, dy * r1 + ny * w * 0.8),
            c + vec2(dx * r1 - nx * w * 0.8, dy * r1 - ny * w * 0.8),
            c + vec2(dx * r0 - nx * w, dy * r0 - ny * w),
        ];
        p.add(Shape::convex_polygon(pts, body, Stroke::new(1.0, edge)));
    }
    p.circle(c, b.s(0.33), body, Stroke::new(1.0, edge));
    p.circle(c, b.s(0.13), Color32::WHITE, Stroke::new(1.0, edge));
}

fn desktop(p: &Painter, b: &Box2) {
    let edge = rgb(64, 64, 64);
    p.rect(b.rect(0.06, 0.12, 0.94, 0.74), b.s(0.05), rgb(80, 80, 80), Stroke::new(1.0, edge), StrokeKind::Inside);
    p.rect_filled(b.rect(0.12, 0.18, 0.88, 0.68), 0.0, rgb(200, 200, 200));
    p.rect_filled(b.rect(0.12, 0.5, 0.88, 0.68), 0.0, rgb(160, 160, 160));
    p.rect_filled(b.rect(0.42, 0.74, 0.58, 0.86), 0.0, edge);
    p.rect_filled(b.rect(0.26, 0.84, 0.74, 0.92), b.s(0.03), edge);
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
