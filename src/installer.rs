use flate2::read::GzDecoder;
use serde_json::Value;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// 内嵌的官方原生 7z（macOS ARM64 gzip 1.2 MB / Windows 7za.exe gzip 472 KB）
#[cfg(not(windows))]
const EMBEDDED_7Z_GZ: &[u8] = include_bytes!("../assets/7z_arm64.gz");

#[cfg(windows)]
const EMBEDDED_7Z_GZ: &[u8] = include_bytes!("../assets/7za.exe.gz");

/// 参考官方 LLC_MOD_Toolbox 的本地安装状态检测结果
#[derive(Debug, Clone, Default)]
pub struct LocalInstallStatus {
    /// 本地已安装的汉化版本号（读取 Info/version.json）
    pub mod_version: Option<String>,
    /// 是否已存在字体（ChineseFont.ttf / .otf 或 BackupFont/ChineseFont.ttf.bak）
    pub font_installed: bool,
    /// 是否检测到自定义备份字体
    pub using_backup_font: bool,
    /// 当前 Lang/config.json 中的 lang 值
    pub active_lang: Option<String>,
}

impl LocalInstallStatus {
    #[allow(dead_code)]
    pub fn mod_version_num(&self) -> Option<i64> {
        self.mod_version
            .as_deref()
            .and_then(|s| s.trim_start_matches('v').parse::<i64>().ok())
    }
}

pub fn lang_root(game_dir: &Path) -> PathBuf {
    game_dir.join("LimbusCompany_Data").join("Lang")
}

pub fn llc_dir(game_dir: &Path) -> PathBuf {
    lang_root(game_dir).join("LLC_zh-CN")
}

/// 检测本地汉化版本与字体状态（对齐官方 InstallService + FontService 逻辑）
pub fn inspect_local_status(game_dir: &Path) -> LocalInstallStatus {
    let llc = llc_dir(game_dir);

    // 1. 字体检测：ChineseFont.ttf / ChineseFont.otf / BackupFont/ChineseFont.ttf.bak 存在其一即可
    let font_dir = llc.join("Font").join("Context");
    let has_ttf = font_dir.join("ChineseFont.ttf").is_file();
    let has_otf = font_dir.join("ChineseFont.otf").is_file();
    let has_backup = llc.join("BackupFont").join("ChineseFont.ttf.bak").is_file();

    // 2. 版本检测：LimbusCompany_Data/Lang/LLC_zh-CN/Info/version.json -> { "version": ... }
    let version_path = llc.join("Info").join("version.json");
    let mod_version = fs::read_to_string(&version_path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|json| match json.get("version") {
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        });

    // 3. Lang/config.json -> { "lang": ... }
    let lang_cfg_path = lang_root(game_dir).join("config.json");
    let active_lang = fs::read_to_string(&lang_cfg_path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|json| json.get("lang").and_then(|v| v.as_str()).map(String::from));

    LocalInstallStatus {
        mod_version,
        font_installed: has_ttf || has_otf || has_backup,
        using_backup_font: has_backup,
        active_lang,
    }
}

/// 判断远程版本是否比本地版本更新（对齐官方整数标签比较逻辑，同时兼容非数字标签）
pub fn is_update_available(local: &LocalInstallStatus, latest_tag: &str) -> bool {
    let Some(local_ver) = local.mod_version.as_deref() else {
        return true;
    };
    let latest_clean = latest_tag.trim().trim_start_matches('v');
    let local_clean = local_ver.trim().trim_start_matches('v');

    match (local_clean.parse::<i64>(), latest_clean.parse::<i64>()) {
        (Ok(cur), Ok(lat)) => cur < lat,
        _ => local_clean != latest_clean,
    }
}

/// 将游戏 Lang/config.json 的 "lang" 字段写入 "LLC_zh-CN"（对齐官方 WriteLCBLangConfig）
pub fn write_lcb_lang_config(game_dir: &Path, lang_value: &str) -> Result<(), String> {
    let config_path = lang_root(game_dir).join("config.json");
    if !config_path.is_file() {
        return Ok(());
    }
    let text = fs::read_to_string(&config_path)
        .map_err(|e| format!("读取 Lang/config.json 失败: {e}"))?;
    let mut json: Value = serde_json::from_str(&text)
        .map_err(|e| format!("解析 Lang/config.json 失败: {e}"))?;
    if let Some(obj) = json.as_object_mut() {
        obj.insert("lang".to_string(), Value::String(lang_value.to_string()));
        let pretty = serde_json::to_string_pretty(&json)
            .map_err(|e| format!("序列化 Lang/config.json 失败: {e}"))?;
        fs::write(&config_path, pretty)
            .map_err(|e| format!("写入 Lang/config.json 失败: {e}"))?;
    }
    Ok(())
}

/// 释放内嵌的原生 7z 到临时路径，解压完成后自动删除
fn with_embedded_7z<F, T>(f: F) -> Result<T, String>
where
    F: FnOnce(&Path) -> Result<T, String>,
{
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_7z = if cfg!(windows) {
        std::env::temp_dir().join(format!("banchen_7za_{}_{}.exe", std::process::id(), stamp))
    } else {
        std::env::temp_dir().join(format!("banchen_7z_{}_{}", std::process::id(), stamp))
    };

    let mut decoder = GzDecoder::new(EMBEDDED_7Z_GZ);
    let mut out = File::create(&temp_7z).map_err(|e| format!("释放 7z 临时文件失败: {e}"))?;
    io::copy(&mut decoder, &mut out).map_err(|e| format!("解压内嵌 7z 失败: {e}"))?;
    drop(out);

    #[cfg(unix)]
    {
        let mut perms = fs::metadata(&temp_7z)
            .map_err(|e| format!("读取 7z 权限失败: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&temp_7z, perms).map_err(|e| format!("设置 7z 可执行权限失败: {e}"))?;
    }

    let result = f(&temp_7z);
    let _ = fs::remove_file(&temp_7z);
    result
}

/// 使用内嵌原生 7z 解压 .7z / .zip 等压缩包到目标目录
pub fn extract_archive(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dest_dir).map_err(|e| format!("无法创建目标目录: {e}"))?;

    with_embedded_7z(|seven_zip| {
        let mut cmd = Command::new(seven_zip);
        cmd.arg("x")
            .arg(archive_path)
            .arg(format!("-o{}", dest_dir.display()))
            .arg("-y");
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        let output = cmd.output().map_err(|e| format!("启动内嵌 7z 失败: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "7z 解压失败 (退出码 {:?}): {}{}",
                output.status.code(),
                stderr.trim(),
                if stderr.trim().is_empty() {
                    stdout.trim()
                } else {
                    ""
                }
            ));
        }

        Ok(())
    })
}
