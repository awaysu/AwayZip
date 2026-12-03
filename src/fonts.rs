//! 字型：英數字用系統介面字型（Windows 為 Segoe UI），中文用系統中文字型。

use std::sync::Arc;

use eframe::egui;

const UI_FONTS: &[&str] = &[
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "/System/Library/Fonts/SFNS.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

const CJK_FONTS: &[&str] = &[
    // Windows
    "C:\\Windows\\Fonts\\msjh.ttc",
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\mingliu.ttc",
    "C:\\Windows\\Fonts\\simsun.ttc",
    // macOS
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/Library/Fonts/Arial Unicode.ttf",
    // Linux
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJKtc-Regular.otf",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
];

fn load_first(list: &[&str]) -> Option<Vec<u8>> {
    list.iter().find_map(|p| std::fs::read(p).ok())
}

/// macOS 新版把蘋方放在 /System/Library/AssetsV2 底下（下載式字型資產）。
fn mac_pingfang() -> Option<Vec<u8>> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let root = std::path::Path::new("/System/Library/AssetsV2");
    for dir in std::fs::read_dir(root).ok()?.flatten() {
        if !dir.file_name().to_string_lossy().contains("Font") {
            continue;
        }
        for asset in std::fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            let p = asset.path().join("AssetData").join("PingFang.ttc");
            if let Ok(b) = std::fs::read(&p) {
                return Some(b);
            }
        }
    }
    None
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut front = Vec::new();
    if let Some(bytes) = load_first(UI_FONTS) {
        fonts.font_data.insert("ui".into(), Arc::new(egui::FontData::from_owned(bytes)));
        front.push("ui".to_string());
    }
    if let Some(bytes) = mac_pingfang().or_else(|| load_first(CJK_FONTS)) {
        fonts.font_data.insert("cjk".into(), Arc::new(egui::FontData::from_owned(bytes)));
        front.push("cjk".to_string());
    }
    let fam = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    for (i, name) in front.iter().enumerate() {
        fam.insert(i, name.clone());
    }
    // 等寬字型只補上中文
    if front.iter().any(|n| n == "cjk") {
        fonts.families.entry(egui::FontFamily::Monospace).or_default().push("cjk".into());
    }
    ctx.set_fonts(fonts);
}
