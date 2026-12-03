//! 介面語言（繁體中文／English）。字串直接以「中文, 英文」成對寫在程式裡。

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Lang {
    #[default]
    #[serde(rename = "zh")]
    Zh,
    #[serde(rename = "en")]
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Zh, Lang::En];

    pub fn label(self) -> &'static str {
        match self {
            Lang::Zh => "繁體中文",
            Lang::En => "English",
        }
    }

    /// 依系統語言決定預設值：中文系統用中文，其他用英文。
    pub fn system() -> Lang {
        #[cfg(windows)]
        {
            // LANGID 的主語言 0x04 = 中文
            let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
            if id & 0x3ff == 0x04 { Lang::Zh } else { Lang::En }
        }
        #[cfg(not(windows))]
        {
            let v = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()));
            if v.is_some_and(|s| s.starts_with("zh")) { Lang::Zh } else { Lang::En }
        }
    }
}

static EN: AtomicBool = AtomicBool::new(false);

pub fn set(lang: Lang) {
    EN.store(lang == Lang::En, Ordering::Relaxed);
}

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

/// 依目前語言選擇字串。
pub fn tr(zh: &'static str, en: &'static str) -> &'static str {
    if self::en() { en } else { zh }
}

/// 依目前語言選擇格式字串：`trf!("共 {n} 個", "{n} items")`。
#[macro_export]
macro_rules! trf {
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::en() { format!($en $(, $arg)*) } else { format!($zh $(, $arg)*) }
    };
}
