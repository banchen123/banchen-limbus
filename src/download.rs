// 下载：GitHub release 查询 + 多线程分块下载
// 对齐原 C# 版 GetLatestReleaseDownloadUrlAsync / DownloadMultiThreadedAsync

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const RELEASE_API: &str =
    "https://api.github.com/repos/LocalizeLimbusCompany/LocalizeLimbusCompany/releases/latest";

const UA: &str = "Mozilla/5.0 (banchen-limbus)";

const CHUNK: usize = 64 * 1024;

/// 下载失败的原因。
///
/// 用枚举而不是裸字符串，是为了让「服务器不支持 Range」与
/// 「用户取消」「真实网络错误」可以区分开 —— 详见
/// `download_multithreaded` 中的回退判断。
#[derive(Debug)]
pub enum DownloadError {
    /// 服务器不支持分段请求，应回退单线程
    NoRange,
    /// 用户主动取消
    Cancelled,
    /// 其它错误
    Other(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownloadError::NoRange => write!(f, "服务器不支持分段下载"),
            DownloadError::Cancelled => write!(f, "已取消"),
            DownloadError::Other(s) => write!(f, "{s}"),
        }
    }
}

impl From<String> for DownloadError {
    fn from(s: String) -> Self {
        DownloadError::Other(s)
    }
}

/// 构造 HTTP 客户端。
///
/// 重要：ureq 3.x 的默认 TLS provider 是 Rustls，而本项目为了控制体积
/// 关闭了 rustls、只启用 native-tls（macOS 走 Security.framework，
/// Windows 走 schannel）。若不显式指定 provider，ureq 会在发出 HTTPS
/// 请求时直接 panic，因此这里必须设置 TlsConfig.provider。
pub fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();

    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .user_agent(UA)
        .tls_config(tls)
        .build()
        .into()
}

/// 拉取最新 release 的 JSON
fn fetch_latest_release(agent: &ureq::Agent) -> Result<serde_json::Value, String> {
    let body = agent
        .get(RELEASE_API)
        .call()
        .map_err(|e| format!("请求 GitHub API 失败: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取响应失败: {e}"))?;

    serde_json::from_str(&body).map_err(|e| format!("解析 release JSON 失败: {e}"))
}

/// 获取最新 release 的标签（即汉化版本号，例如 "2026100501"）。
/// 对应 LLC_MOD_Toolbox 里的 GetLatestModVersion。
pub fn release_tag(agent: &ureq::Agent) -> Result<String, String> {
    let json = fetch_latest_release(agent)?;
    json.get("tag_name")
        .and_then(|t| t.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "release 中没有 tag_name".to_string())
}

/// 查询最新 release 中的汉化包下载地址（优先 .7z）
pub fn latest_release_url(agent: &ureq::Agent) -> Result<String, String> {
    let json = fetch_latest_release(agent)?;

    let assets = json
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or("release 中没有 assets 字段")?;

    // 优先 .7z（体积更小），否则退回 .zip
    let mut fallback: Option<String> = None;
    for asset in assets {
        let Some(url) = asset.get("browser_download_url").and_then(|u| u.as_str()) else {
            continue;
        };
        if url.ends_with(".7z") {
            return Ok(url.to_string());
        }
        if url.ends_with(".zip") && fallback.is_none() {
            fallback = Some(url.to_string());
        }
    }

    fallback.ok_or_else(|| "未找到可下载的汉化包".to_string())
}

/// 多线程分块下载。
///
/// 修复了原版的一个缺陷：原实现把整个文件读到内存再切分，大文件会占用
/// 数倍内存；这里改为每个线程用 Range 请求流式写入独立分片，最后合并。
///
/// `progress` 传入 (已下载字节, 总字节)，由调用方决定刷新频率。
pub fn download_multithreaded(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    threads: usize,
    cancel: Arc<AtomicBool>,
    downloaded: Arc<AtomicU64>,
    total_out: Arc<AtomicU64>,
    progress: impl Fn(u64, u64) + Send + Sync + 'static,
) -> Result<(), DownloadError> {
    let threads = threads.max(1);

    let total = probe_size(agent, url)?;
    total_out.store(total, Ordering::Relaxed);

    if total > 0 && threads > 1 {
        match download_ranged(agent, url, dest, total, threads, &cancel, &downloaded, &progress) {
            Ok(()) => return Ok(()),

            // 只有「服务器不支持 Range」才回退单线程。
            // 注意：绝不能对 Cancelled / Other 回退 —— 尤其是取消标志可能
            // 已被失败路径置位，此时回退会立刻再次失败并掩盖真实错误。
            Err(DownloadError::NoRange) => {
                downloaded.store(0, Ordering::Relaxed);
                let _ = fs::remove_file(dest);
            }
            Err(e) => return Err(e),
        }
    }

    download_single(agent, url, dest, &cancel, &downloaded, total, &progress)
        .map_err(DownloadError::Other)
}

/// 探测文件总大小；同时确认服务器是否支持分段请求
fn probe_size(agent: &ureq::Agent, url: &str) -> Result<u64, DownloadError> {
    let resp = agent
        .get(url)
        .header("Range", "bytes=0-0")
        .call()
        .map_err(|e| DownloadError::Other(format!("探测文件大小失败: {e}")))?;

    let status = resp.status().as_u16();
    if status == 200 {
        // 返回 200 说明服务器忽略了 Range，直接给全量数据
        return Err(DownloadError::NoRange);
    }

    if let Some(cr) = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
    {
        if let Some(total) = cr.rsplit('/').next().and_then(|t| t.trim().parse::<u64>().ok()) {
            return Ok(total);
        }
    }

    // 206 但没有 Content-Range：少见，退回按长度处理
    if let Some(len) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        return Ok(len);
    }

    Ok(0)
}

fn download_ranged(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    total: u64,
    threads: usize,
    cancel: &Arc<AtomicBool>,
    downloaded: &Arc<AtomicU64>,
    progress: &(impl Fn(u64, u64) + Send + Sync + 'static),
) -> Result<(), DownloadError> {
    let per = total.div_ceil(threads as u64);
    let mut parts: Vec<PathBuf> = Vec::new();

    // 内部失败信号：与对外的 cancel 分开，避免污染取消语义
    let failed = Arc::new(AtomicBool::new(false));
    let err_slot: Arc<Mutex<Option<DownloadError>>> = Arc::new(Mutex::new(None));

    std::thread::scope(|scope| {
        for i in 0..threads {
            let start = i as u64 * per;
            if start >= total {
                break;
            }
            let end = ((start + per).min(total)) - 1;
            let part = dest.with_extension(format!("part{i}"));
            parts.push(part.clone());

            let agent = agent.clone();
            let url = url.to_string();
            let cancel = Arc::clone(cancel);
            let failed = Arc::clone(&failed);
            let downloaded = Arc::clone(downloaded);
            let err_slot = Arc::clone(&err_slot);
            let progress = progress;

            scope.spawn(move || {
                let result =
                    fetch_range(&agent, &url, start, end, &part, &cancel, &failed, &downloaded);

                if let Err(e) = result {
                    // 只记录第一个错误，并通知其它线程停止
                    let mut slot = err_slot.lock().unwrap();
                    if slot.is_none() {
                        *slot = Some(e);
                    }
                    drop(slot);
                    failed.store(true, Ordering::Relaxed);
                }
                progress(downloaded.load(Ordering::Relaxed), total);
            });
        }
    });

    if let Some(e) = err_slot.lock().unwrap().take() {
        for p in &parts {
            let _ = fs::remove_file(p);
        }
        return Err(e);
    }

    // 合并分片
    let mut out = File::create(dest).map_err(|e| DownloadError::Other(format!("创建目标文件失败: {e}")))?;
    for p in &parts {
        let mut f =
            File::open(p).map_err(|e| DownloadError::Other(format!("打开分片失败: {e}")))?;
        std::io::copy(&mut f, &mut out)
            .map_err(|e| DownloadError::Other(format!("合并分片失败: {e}")))?;
        let _ = fs::remove_file(p);
    }
    out.flush()
        .map_err(|e| DownloadError::Other(format!("写入失败: {e}")))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn fetch_range(
    agent: &ureq::Agent,
    url: &str,
    start: u64,
    end: u64,
    part: &Path,
    cancel: &Arc<AtomicBool>,
    failed: &Arc<AtomicBool>,
    downloaded: &Arc<AtomicU64>,
) -> Result<(), DownloadError> {
    // 网络抖动（连接被重置、超时）在真实 CDN 上很常见，
    // 单个分片偶发失败不应让整个下载失败。最多重试 3 次。
    const MAX_ATTEMPTS: u32 = 3;
    let mut last_err = DownloadError::Other("未知错误".to_string());

    for attempt in 0..MAX_ATTEMPTS {
        if attempt > 0 {
            if cancel.load(Ordering::Relaxed) || failed.load(Ordering::Relaxed) {
                return Err(DownloadError::Cancelled);
            }
            // 简单退避后重试
            std::thread::sleep(Duration::from_millis(400 * attempt as u64));
        }

        match fetch_range_once(agent, url, start, end, part, cancel, failed, downloaded) {
            Ok(()) => return Ok(()),
            // 不支持分段 / 已取消：确定性结果，重试没有意义
            Err(e @ DownloadError::NoRange) => return Err(e),
            Err(e @ DownloadError::Cancelled) => return Err(e),
            Err(e) => last_err = e,
        }
    }

    Err(last_err)
}

#[allow(clippy::too_many_arguments)]
fn fetch_range_once(
    agent: &ureq::Agent,
    url: &str,
    start: u64,
    end: u64,
    part: &Path,
    cancel: &Arc<AtomicBool>,
    failed: &Arc<AtomicBool>,
    downloaded: &Arc<AtomicU64>,
) -> Result<(), DownloadError> {
    let mut resp = agent
        .get(url)
        .header("Range", &format!("bytes={start}-{end}"))
        .call()
        .map_err(|e| DownloadError::Other(format!("分片请求失败: {e}")))?;

    // 若服务器对带 Range 的请求仍返回 200，说明不支持分段
    let status = resp.status().as_u16();
    if status == 200 {
        return Err(DownloadError::NoRange);
    }

    let mut file =
        File::create(part).map_err(|e| DownloadError::Other(format!("创建分片失败: {e}")))?;
    let mut reader = resp.body_mut().as_reader();
    let mut buf = vec![0u8; CHUNK];
    let mut written: u64 = 0;

    loop {
        if failed.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
            // 回退本分片已计入的进度，避免重试后进度累加超过总量
            downloaded.fetch_sub(written, Ordering::Relaxed);
            return Err(DownloadError::Cancelled);
        }

        // 关键：分片下载**过程中**也要检查取消。
        // 原来只在分片开始前查一次，一个分片要跑很久，点了取消没反应。
        if failed.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
            downloaded.fetch_sub(written, Ordering::Relaxed);
            return Err(DownloadError::Cancelled);
        }

        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                downloaded.fetch_sub(written, Ordering::Relaxed);
                return Err(DownloadError::Other(format!("读取数据失败: {e}")));
            }
        };
        if n == 0 {
            break;
        }
        if let Err(e) = file.write_all(&buf[..n]) {
            downloaded.fetch_sub(written, Ordering::Relaxed);
            return Err(DownloadError::Other(format!("写入分片失败: {e}")));
        }
        written += n as u64;
        downloaded.fetch_add(n as u64, Ordering::Relaxed);
    }

    file.flush()
        .map_err(|e| DownloadError::Other(format!("刷新分片失败: {e}")))?;
    Ok(())
}

fn download_single(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    downloaded: &Arc<AtomicU64>,
    total: u64,
    progress: &(impl Fn(u64, u64) + Send + Sync + 'static),
) -> Result<(), String> {
    let mut resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("下载失败: {e}"))?;

    let mut file = File::create(dest).map_err(|e| format!("创建文件失败: {e}"))?;
    let mut reader = resp.body_mut().as_reader();
    let mut buf = vec![0u8; CHUNK];

    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(dest);
            return Err("已取消".to_string());
        }
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(dest);
            return Err("已取消".to_string());
        }

        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("读取数据失败: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入文件失败: {e}"))?;
        let done = downloaded.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
        progress(done, total);
    }

    file.flush().map_err(|e| format!("刷新文件失败: {e}"))?;
    Ok(())
}
