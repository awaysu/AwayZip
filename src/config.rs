use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::archive::{Level, OutFormat};
use crate::i18n::Lang;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 點選壓縮檔時直接顯示內容，不再詢問
    pub auto_show_archive: bool,
    pub last_dir: Option<PathBuf>,
    pub format: OutFormat,
    pub level: Level,
    /// 介面語言；沒設定時依系統語言
    pub language: Option<Lang>,
    /// 左邊清單顯示全部檔案；預設只顯示資料夾和壓縮檔
    pub show_all_files: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { auto_show_archive: false, last_dir: None, format: OutFormat::Zip, level: Level::Normal, language: None, show_all_files: false }
    }
}

fn path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("AwayZip").join("config.json"))
}

impl Config {
    pub fn load() -> Self {
        path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn lang(&self) -> Lang {
        self.language.unwrap_or_else(Lang::system)
    }

    pub fn save(&self) {
        if let Some(p) = path() {
            if let Some(dir) = p.parent() {
                let _ = fs::create_dir_all(dir);
            }
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = fs::write(p, s);
            }
        }
    }
}
