use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// 节点类型，方便对接不同形态的服务器
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// 自建服务器 JSON 接口：返回 { version, url, font_url?, sha256? }
    CustomApi,
    /// GitHub Releases API（直连官方）
    GithubRelease,
    /// GitHub 加速代理前缀（拼接到官方下载链接前）
    GithubProxy,
    /// 直接指向 .7z / .zip 汉化包文件的 HTTP 直链
    DirectFile,
}

impl NodeKind {
    pub fn label(&self) -> &'static str {
        match self {
            NodeKind::CustomApi => "自建 API",
            NodeKind::GithubRelease => "GitHub 官方",
            NodeKind::GithubProxy => "GitHub 代理",
            NodeKind::DirectFile => "直链文件",
        }
    }

    #[allow(dead_code)]
    pub const ALL: [NodeKind; 4] = [
        NodeKind::CustomApi,
        NodeKind::GithubRelease,
        NodeKind::GithubProxy,
        NodeKind::DirectFile,
    ];
}

impl std::fmt::Display for NodeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeConfig {
    pub id: String,
    pub name: String,
    pub kind: NodeKind,
    pub url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

fn default_threads() -> usize {
    8
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub game_path: Option<String>,
    pub active_node_id: String,
    #[serde(default = "default_true")]
    pub install_font: bool,
    #[serde(default)]
    pub dark_mode: bool,
    #[serde(default = "default_threads")]
    pub download_threads: usize,
    pub nodes: Vec<NodeConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            game_path: None,
            active_node_id: "nas-duonas".to_string(),
            install_font: true,
            dark_mode: false,
            download_threads: 8,
            nodes: vec![
                NodeConfig {
                    id: "nas-duonas".to_string(),
                    name: "班陈自建节点".to_string(),
                    kind: NodeKind::CustomApi,
                    url: "https://duonas.cn:23111/limbus-mod/latest.json".to_string(),
                    description: "duonas.cn:23111 每 5 分钟自动同步汉化 + 固定字体".to_string(),
                    enabled: true,
                },
                NodeConfig {
                    id: "banchen-ai".to_string(),
                    name: "班陈ai汉化".to_string(),
                    kind: NodeKind::CustomApi,
                    url: "https://duonas.cn:23111/limbus-ai/latest.json".to_string(),
                    description: "duonas.cn:23111 手动维护的 AI 汉化通道".to_string(),
                    enabled: true,
                },
                NodeConfig {
                    id: "zero-test".to_string(),
                    name: "0协会测试汉化通道".to_string(),
                    kind: NodeKind::CustomApi,
                    url: "https://duonas.cn:23111/limbus-zero-test/latest.json".to_string(),
                    description: "duonas.cn:23111 手动维护的 0协会测试汉化通道".to_string(),
                    enabled: true,
                },
                NodeConfig {
                    id: "github-direct".to_string(),
                    name: "GitHub 官方直连".to_string(),
                    kind: NodeKind::GithubRelease,
                    url: "https://api.github.com/repos/LocalizeLimbusCompany/LocalizeLimbusCompany/releases/latest".to_string(),
                    description: "直接从 LocalizeLimbusCompany 官方 Release 拉取最新汉化包".to_string(),
                    enabled: true,
                },
            ],
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("banchen-limbus");
        base.join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text) {
                let defaults = Self::default().nodes;
                if cfg.nodes.is_empty() {
                    cfg.nodes = defaults;
                } else {
                    // 自动补齐新增的内置节点（兼容旧版 config.json）
                    for d in defaults {
                        if !cfg.nodes.iter().any(|n| n.id == d.id) {
                            cfg.nodes.push(d);
                        }
                    }
                }
                if !cfg.nodes.iter().any(|n| n.id == cfg.active_node_id) {
                    if let Some(first) = cfg.nodes.first() {
                        cfg.active_node_id = first.id.clone();
                    }
                }
                cfg.download_threads = cfg.download_threads.clamp(1, 16);
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("序列化配置失败: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("写入配置文件失败: {e}"))
    }

    pub fn active_node(&self) -> Option<&NodeConfig> {
        self.nodes
            .iter()
            .find(|n| n.id == self.active_node_id)
            .or_else(|| self.nodes.first())
    }
}
