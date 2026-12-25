use crate::config::{NodeConfig, NodeKind};
use reqwest::Client;
use serde::Deserialize;
use std::time::{Duration, Instant};

const OFFICIAL_GITHUB_LATEST: &str =
    "https://api.github.com/repos/LocalizeLimbusCompany/LocalizeLimbusCompany/releases/latest";
pub const OFFICIAL_FONT_URL: &str =
    "https://raw.githubusercontent.com/LocalizeLimbusCompany/LocalizeLimbusCompany/refs/heads/main/Fonts/LLCCN-Font.7z";

/// 解析节点后得到的汉化包信息
#[derive(Debug, Clone)]
pub struct ResolvedRelease {
    pub version: String,
    pub download_url: String,
    pub font_url: Option<String>,
    pub file_name: String,
}

#[derive(Debug, Clone)]
pub enum PingResult {
    Ok(u128),
    Err(String),
}

#[derive(Debug, Deserialize)]
struct CustomManifest {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    font_url: Option<String>,
    #[serde(default)]
    file_name: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent("banchen-limbus-rs/0.1")
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))
}

/// 测试节点延迟（毫秒）
pub async fn ping_node(node: &NodeConfig) -> PingResult {
    let client = match Client::builder()
        .user_agent("banchen-limbus-rs/0.1")
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(8))
        .build()
    {
        Ok(c) => c,
        Err(e) => return PingResult::Err(e.to_string()),
    };

    let url = node.url.trim();
    if url.is_empty() {
        return PingResult::Err("地址为空".to_string());
    }

    let start = Instant::now();
    let res = match node.kind {
        NodeKind::GithubRelease | NodeKind::CustomApi => client.get(url).send().await,
        NodeKind::DirectFile | NodeKind::GithubProxy => client.head(url).send().await,
    };

    match res {
        Ok(resp) => {
            let ms = start.elapsed().as_millis();
            // 代理前缀根路径可能返回 404/405，只要连通服务器即视为可达
            if resp.status().is_success()
                || (node.kind == NodeKind::GithubProxy && resp.status().as_u16() < 500)
            {
                PingResult::Ok(ms)
            } else {
                PingResult::Err(format!("HTTP {}", resp.status().as_u16()))
            }
        }
        Err(e) => {
            if e.is_timeout() {
                PingResult::Err("超时".to_string())
            } else {
                PingResult::Err("不可达".to_string())
            }
        }
    }
}

/// 从指定节点解析最新汉化包下载地址
pub async fn resolve_release(client: &Client, node: &NodeConfig) -> Result<ResolvedRelease, String> {
    let url = node.url.trim();
    if url.is_empty() {
        return Err("节点地址不能为空".to_string());
    }

    match node.kind {
        NodeKind::CustomApi => resolve_custom_api(client, url).await,
        NodeKind::GithubRelease => resolve_github_release(client, url, None).await,
        NodeKind::GithubProxy => {
            let prefix = url.trim_end_matches('/');
            resolve_github_release(client, OFFICIAL_GITHUB_LATEST, Some(prefix)).await
        }
        NodeKind::DirectFile => {
            let file_name = extract_file_name(url, "LimbusLocalize.7z");
            Ok(ResolvedRelease {
                version: "direct".to_string(),
                download_url: url.to_string(),
                font_url: None,
                file_name,
            })
        }
    }
}

async fn resolve_custom_api(client: &Client, api_url: &str) -> Result<ResolvedRelease, String> {
    let resp = client
        .get(api_url)
        .send()
        .await
        .map_err(|e| format!("请求自建节点失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("自建节点返回 HTTP {}", resp.status()));
    }

    let manifest: CustomManifest = resp
        .json()
        .await
        .map_err(|e| format!("解析自建节点 JSON 失败: {e}"))?;

    if manifest.url.trim().is_empty() {
        return Err(manifest
            .error
            .unwrap_or_else(|| "该通道暂未放置汉化包文件".to_string()));
    }

    let file_name = manifest
        .file_name
        .unwrap_or_else(|| extract_file_name(&manifest.url, "LimbusLocalize.7z"));

    Ok(ResolvedRelease {
        version: manifest.version.unwrap_or_else(|| "latest".to_string()),
        download_url: manifest.url,
        font_url: manifest.font_url,
        file_name,
    })
}

async fn resolve_github_release(
    client: &Client,
    api_url: &str,
    proxy_prefix: Option<&str>,
) -> Result<ResolvedRelease, String> {
    let resp = client
        .get(api_url)
        .send()
        .await
        .map_err(|e| format!("请求 GitHub Release 失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API 返回 HTTP {}", resp.status()));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("解析 GitHub Release JSON 失败: {e}"))?;

    let asset = release
        .assets
        .into_iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".7z") || lower.ends_with(".zip")
        })
        .ok_or_else(|| "未在最新 Release 中找到 .7z 或 .zip 汉化包".to_string())?;

    let download_url = match proxy_prefix {
        Some(prefix) => format!("{prefix}/{}", asset.browser_download_url),
        None => asset.browser_download_url,
    };
    let font_url = match proxy_prefix {
        Some(prefix) => Some(format!("{prefix}/{OFFICIAL_FONT_URL}")),
        None => Some(OFFICIAL_FONT_URL.to_string()),
    };

    Ok(ResolvedRelease {
        version: release.tag_name,
        download_url,
        font_url,
        file_name: asset.name,
    })
}

fn extract_file_name(url: &str, fallback: &str) -> String {
    url.split('?')
        .next()
        .and_then(|s| s.rsplit('/').next())
        .filter(|s| !s.is_empty() && (s.ends_with(".7z") || s.ends_with(".zip")))
        .unwrap_or(fallback)
        .to_string()
}
