//! 檢查更新：向 awaysu.cc 的軟體 API 查詢（和 AwayPhotoRawEditor 相同）。
//! 由伺服器比較版本（`update_available`）；有新版時再用 `action=changelog&version=` 取得那一版的更新說明。
//! 只有使用者按「檢查更新」才會連線，啟動時不會自動查詢。

use std::time::Duration;

const API_URL: &str = "https://www.awaysu.cc/software/api.php";
const APP_SLUG: &str = "awayzip";
pub const PAGE_URL: &str = "https://www.awaysu.cc/software/awayzip";
pub const SOURCE_URL: &str = "https://github.com/awaysu/AwayZip";
/// 更新說明太長時截斷
const MAX_NOTES_CHARS: usize = 900;

#[derive(Debug, Clone, PartialEq)]
pub struct UpdateInfo {
    pub update_available: bool,
    /// 不含開頭的 "v"
    pub latest_version: String,
    /// 只有在有新版時才會取得；網站沒有說明時是空字串
    pub notes: String,
    pub page_url: String,
}

pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into()
}

fn get_json(agent: &ureq::Agent, url: &str) -> Option<serde_json::Value> {
    // 有些主機會拒絕沒有 User-Agent 的要求
    let mut res = agent.get(url).header("User-Agent", format!("AwayZip/{}", env!("CARGO_PKG_VERSION"))).call().ok()?;
    let body = res.body_mut().read_to_string().ok()?;
    // 主機出問題時常回 HTML 錯誤頁
    serde_json::from_str(&body).ok()
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// 網站上的最新版本。任何失敗（離線、逾時、回應不正確）都回傳 None。
pub fn fetch(version: &str) -> Option<UpdateInfo> {
    let agent = agent();
    let url = format!("{API_URL}?action=check_update&app={APP_SLUG}&platform={}&version={}", platform(), encode(version));
    let root = get_json(&agent, &url)?;
    parse_check(&root).map(|mut info| {
        if info.update_available {
            info.notes = fetch_notes(&agent, &info.latest_version);
        }
        info
    })
}

/// 解析 `check_update` 的回應（不含更新說明）。
pub fn parse_check(root: &serde_json::Value) -> Option<UpdateInfo> {
    if root.get("ok")?.as_bool() != Some(true) {
        return None;
    }
    let latest = root.get("latest_version")?.as_str()?.trim().trim_start_matches('v').to_string();
    if latest.is_empty() {
        return None;
    }
    let page = root.get("page_url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or(PAGE_URL).to_string();
    Some(UpdateInfo { update_available: root.get("update_available").and_then(|v| v.as_bool()) == Some(true), latest_version: latest, notes: String::new(), page_url: page })
}

fn fetch_notes(agent: &ureq::Agent, version: &str) -> String {
    let url = format!("{API_URL}?action=changelog&app={APP_SLUG}&version={}", encode(version));
    get_json(agent, &url).map(|r| parse_notes(&r)).unwrap_or_default()
}

/// `changelog` 回應中第一筆的說明，去掉前後空白並限制長度。
pub fn parse_notes(root: &serde_json::Value) -> String {
    if root.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return String::new();
    }
    let notes = root.get("entries").and_then(|e| e.as_array()).and_then(|a| a.first()).and_then(|e| e.get("notes")).and_then(|n| n.as_str()).unwrap_or("").trim();
    if notes.chars().count() <= MAX_NOTES_CHARS {
        notes.to_string()
    } else {
        notes.chars().take(MAX_NOTES_CHARS).collect::<String>().trim_end().to_string() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_api_answers() {
        let v: serde_json::Value = serde_json::from_str(r#"{"ok":true,"latest_version":"v1.1.1","update_available":true,"page_url":""}"#).unwrap();
        let i = parse_check(&v).unwrap();
        assert_eq!((i.update_available, i.latest_version.as_str(), i.page_url.as_str()), (true, "1.1.1", PAGE_URL));
        let v: serde_json::Value = serde_json::from_str(r#"{"ok":true,"latest_version":"1.0.0","update_available":null}"#).unwrap();
        assert!(!parse_check(&v).unwrap().update_available);
        let v: serde_json::Value = serde_json::from_str(r#"{"ok":false}"#).unwrap();
        assert!(parse_check(&v).is_none());
        let n: serde_json::Value = serde_json::from_str(r#"{"ok":true,"entries":[{"notes":"  修正 A\n新增 B  "}]}"#).unwrap();
        assert_eq!(parse_notes(&n), "修正 A\n新增 B");
        assert_eq!(encode("a b"), "a%20b");
    }

    /// 實際連線：`cargo test live_update_check -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_update_check() {
        let r = fetch(env!("CARGO_PKG_VERSION"));
        println!("check_update({}) on {} → {r:#?}", env!("CARGO_PKG_VERSION"), platform());
        assert!(r.is_some(), "no answer from the server");
    }
}
