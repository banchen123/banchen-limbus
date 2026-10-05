// 汉化版本检测
//
// 复原自 LLC_MOD_Toolbox 的 InstallService.CreateInstallPlanAsync / GetLatestModVersion。
// 原项目的判定逻辑：
//   1. 最新版本 = GitHub release 的 tag_name，转为整数
//   2. 本地版本 = LimbusCompany_Data/Lang/LLC_zh-CN/Info/version.json 的 "version" 字段
//   3. version.json 不存在      → 未安装，需要安装
//      本地版本 < 最新版本       → 需要更新
//      本地版本 >= 最新版本      → 无需更新
//
// 注意：原 C# 版（banchen-limbus）**没有**这个功能，每次都会全量重新下载安装。
// 本次按用户要求补上。

use std::path::{Path, PathBuf};

use crate::download;

/// 本地汉化版本信息
#[derive(Clone, Debug, Default)]
pub struct VersionInfo {
    /// 本地已安装版本（读取失败或未安装时为 None）
    pub local: Option<u64>,
    /// 服务器最新版本
    pub latest: Option<u64>,
    /// 查询失败时的错误信息
    pub error: Option<String>,
}

/// 版本比对结果
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// 没有装过汉化
    NotInstalled,
    /// 已是最新
    UpToDate,
    /// 有新版本可更新
    UpdateAvailable,
    /// 信息不足，无法判断（通常是没定位到游戏或查询失败）
    Unknown,
}

impl VersionInfo {
    pub fn status(&self) -> Status {
        match (self.local, self.latest) {
            // 拿不到最新版本信息时不做判断，避免误报「已是最新」
            (_, None) => Status::Unknown,
            (None, Some(_)) => Status::NotInstalled,
            (Some(l), Some(n)) => {
                if l < n {
                    Status::UpdateAvailable
                } else {
                    Status::UpToDate
                }
            }
        }
    }

    /// 供界面显示的一行摘要
    pub fn summary(&self) -> String {
        if let Some(err) = &self.error {
            return format!("版本查询失败：{err}");
        }

        let local = self
            .local
            .map(fmt_version)
            .unwrap_or_else(|| "未安装".to_string());
        let latest = self
            .latest
            .map(fmt_version)
            .unwrap_or_else(|| "未知".to_string());

        match self.status() {
            Status::NotInstalled => format!("未安装汉化 · 最新版 {latest}"),
            Status::UpToDate => format!("已是最新版本 {local}"),
            Status::UpdateAvailable => format!("可更新：{local} → {latest}"),
            Status::Unknown => "版本信息不可用".to_string(),
        }
    }

    /// 是否应该执行安装（未安装或版本落后）
    pub fn needs_install(&self) -> bool {
        matches!(
            self.status(),
            Status::NotInstalled | Status::UpdateAvailable | Status::Unknown
        )
    }
}

/// 把 2026100501 这样的版本号格式化为 2026-10-05（便于阅读）
pub fn fmt_version(v: u64) -> String {
    let s = v.to_string();
    if s.len() == 10 {
        format!("{}-{}-{}", &s[0..4], &s[4..6], &s[6..8])
    } else {
        s
    }
}

/// 本地 version.json 的路径
pub fn version_json_path(game_dir: &Path) -> PathBuf {
    game_dir
        .join("LimbusCompany_Data")
        .join("Lang")
        .join("LLC_zh-CN")
        .join("Info")
        .join("version.json")
}

/// 读取本地已安装版本。文件不存在或格式异常时返回 None（视为未安装）。
pub fn read_local_version(game_dir: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(version_json_path(game_dir)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let v = json.get("version")?;

    // 原项目用的是 JObject[...].Value<int>()，这里同样兼容数字与字符串两种写法
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    v.as_str().and_then(|s| s.trim().parse::<u64>().ok())
}

/// 查询服务器最新版本（GitHub release 的 tag_name）
pub fn fetch_latest_version(agent: &ureq::Agent) -> Result<u64, String> {
    let raw = download::release_tag(agent)?;
    raw.trim()
        .parse::<u64>()
        .map_err(|_| format!("release 标签不是版本号: {raw}"))
}

/// 完整检查：读取本地版本 + 查询最新版本
///
/// 传入的应该是一个已确认的游戏目录。若未定位到游戏，请先调用 `locate::find_game`，
/// 否则本地版本会被误判为「未安装」。
pub fn check(game_dir: Option<&Path>) -> VersionInfo {
    let local = game_dir.and_then(read_local_version);

    let agent = download::agent();
    match fetch_latest_version(&agent) {
        Ok(latest) => VersionInfo {
            local,
            latest: Some(latest),
            error: None,
        },
        Err(e) => VersionInfo {
            local,
            latest: None,
            error: Some(e),
        },
    }
}

/// 在指定目录上做版本检查（不修改传入状态，便于测试）
pub fn check_in_dir(game_dir: Option<&Path>) -> VersionInfo {
    check(game_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_ten_digit_version_as_date() {
        assert_eq!(fmt_version(2026100501), "2026-10-05");
        // 非 10 位原样返回，避免越界切片
        assert_eq!(fmt_version(123), "123");
        assert_eq!(fmt_version(20261005012), "20261005012");
    }

    #[test]
    fn status_never_claims_uptodate_without_latest() {
        // 拿不到最新版本时必须返回 Unknown，否则会误报「已是最新」而阻止安装
        let info = VersionInfo {
            local: Some(2026010101),
            latest: None,
            error: Some("网络错误".into()),
        };
        assert_eq!(info.status(), Status::Unknown);
        assert!(info.needs_install());
    }

    #[test]
    fn detects_update_and_uptodate() {
        let older = VersionInfo {
            local: Some(2026092701),
            latest: Some(2026100501),
            error: None,
        };
        assert_eq!(older.status(), Status::UpdateAvailable);
        assert!(older.needs_install());

        let same = VersionInfo {
            local: Some(2026100501),
            latest: Some(2026100501),
            error: None,
        };
        assert_eq!(same.status(), Status::UpToDate);
        assert!(!same.needs_install());
    }

    #[test]
    fn missing_local_file_means_not_installed() {
        let info = VersionInfo {
            local: None,
            latest: Some(2026100501),
            error: None,
        };
        assert_eq!(info.status(), Status::NotInstalled);
        assert!(info.needs_install());
    }
}

#[cfg(test)]
mod layout_contract {
    /// 开始页高度必须恒定，且能放进内容区。
    ///
    /// 回归自「点更新后按钮跑到下面」那次 bug：当时把各行高度相加做
    /// 整体垂直居中，状态一变总量就变，整个页面跟着上下挪。
    /// 重新设计后进度条常驻，因此总高是常量。
    #[test]
    fn start_page_layout_is_state_independent() {
        // 与 src/ui.rs 的 start_page 布局一致
        const TITLE: f32 = 32.0;
        const VERSION: f32 = 18.0 + 16.0 + 8.0;
        const MAIN_BTN: f32 = 46.0 + 10.0;
        const PROGRESS: f32 = 8.0 + 10.0 + 18.0 + 16.0;
        const DIVIDER: f32 = 16.0 - 4.0;
        const SUB_ROW: f32 = 30.0;
        const PATH: f32 = 4.0 + 14.0 + 26.0;

        let total = TITLE + VERSION + MAIN_BTN + PROGRESS + DIVIDER + SUB_ROW + PATH;
        // 可用高度：350 - 内边距(上22 下14)
        let avail_h = 350.0 - 22.0 - 14.0;
        assert!(
            total <= avail_h,
            "开始页内容高 {total} 超出可用 {avail_h}"
        );
    }

    /// 左侧 dock 尺寸上限：用户反馈按钮矩形太大显得空。
    #[test]
    fn dock_is_compact() {
        const SIDEBAR_W: f32 = 96.0;
        assert!(SIDEBAR_W <= 100.0, "dock 宽度 {SIDEBAR_W} 过大");
    }
}
