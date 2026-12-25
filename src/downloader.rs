use futures_util::StreamExt;
use reqwest::header::{ACCEPT_RANGES, CONTENT_LENGTH, RANGE};
use reqwest::Client;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::fs::{self, File};
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Copy)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: u64,
}

impl DownloadProgress {
    pub fn ratio(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.downloaded as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// 多线程 HTTP Range 下载，不支持 Range 时自动回退单线程；出错时自动清理临时目录。
pub async fn download_file<F>(
    client: &Client,
    url: &str,
    dest: &Path,
    threads: usize,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    let head = client.head(url).send().await;
    let (total_bytes, supports_range, final_url) = match head {
        Ok(resp) if resp.status().is_success() => {
            let total = resp
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let range_ok = resp
                .headers()
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.eq_ignore_ascii_case("bytes"))
                .unwrap_or(false);
            (total, range_ok, resp.url().to_string())
        }
        _ => (0, false, url.to_string()),
    };

    let on_progress = Arc::new(on_progress);
    let use_threads = threads.clamp(1, 16);

    if supports_range && total_bytes > 512 * 1024 && use_threads > 1 {
        download_ranged(client, &final_url, dest, total_bytes, use_threads, on_progress).await
    } else {
        download_single(client, url, dest, on_progress).await
    }
}

async fn download_single<F>(
    client: &Client,
    url: &str,
    dest: &Path,
    on_progress: Arc<F>,
) -> Result<(), String>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("下载请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下载失败，HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut file = File::create(dest)
        .await
        .map_err(|e| format!("创建目标文件失败: {e}"))?;

    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("读取下载流失败: {e}"))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("写入文件失败: {e}"))?;
        downloaded += bytes.len() as u64;
        on_progress(DownloadProgress { downloaded, total });
    }

    file.flush()
        .await
        .map_err(|e| format!("刷新文件失败: {e}"))?;
    Ok(())
}

async fn download_ranged<F>(
    client: &Client,
    url: &str,
    dest: &Path,
    total_bytes: u64,
    threads: usize,
    on_progress: Arc<F>,
) -> Result<(), String>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    let temp_dir = std::env::temp_dir().join(format!(
        "banchen_dl_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&temp_dir)
        .await
        .map_err(|e| format!("创建临时下载目录失败: {e}"))?;

    let result = download_ranged_inner(
        client,
        url,
        dest,
        &temp_dir,
        total_bytes,
        threads,
        on_progress,
    )
    .await;

    // 无论成功还是失败，都清理临时分片目录
    let _ = fs::remove_dir_all(&temp_dir).await;
    result
}

async fn download_ranged_inner<F>(
    client: &Client,
    url: &str,
    dest: &Path,
    temp_dir: &Path,
    total_bytes: u64,
    threads: usize,
    on_progress: Arc<F>,
) -> Result<(), String>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    let chunk_size = total_bytes / threads as u64;
    let downloaded = Arc::new(AtomicU64::new(0));
    let mut handles = Vec::with_capacity(threads);
    let mut part_paths: Vec<PathBuf> = Vec::with_capacity(threads);

    for i in 0..threads {
        let start = i as u64 * chunk_size;
        let end = if i == threads - 1 {
            total_bytes - 1
        } else {
            start + chunk_size - 1
        };
        let part_path = temp_dir.join(format!("part_{i}"));
        part_paths.push(part_path.clone());

        let client = client.clone();
        let url = url.to_string();
        let downloaded = Arc::clone(&downloaded);
        let on_progress = Arc::clone(&on_progress);

        handles.push(tokio::spawn(async move {
            let resp = client
                .get(&url)
                .header(RANGE, format!("bytes={start}-{end}"))
                .send()
                .await
                .map_err(|e| format!("分片 {i} 请求失败: {e}"))?;

            if !resp.status().is_success() {
                return Err(format!("分片 {i} 返回 HTTP {}", resp.status()));
            }

            let mut file = File::create(&part_path)
                .await
                .map_err(|e| format!("创建分片文件失败: {e}"))?;

            let mut stream = resp.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let bytes = chunk.map_err(|e| format!("分片 {i} 读取失败: {e}"))?;
                file.write_all(&bytes)
                    .await
                    .map_err(|e| format!("分片 {i} 写入失败: {e}"))?;
                let cur = downloaded.fetch_add(bytes.len() as u64, Ordering::Relaxed)
                    + bytes.len() as u64;
                on_progress(DownloadProgress {
                    downloaded: cur,
                    total: total_bytes,
                });
            }

            file.flush()
                .await
                .map_err(|e| format!("分片 {i} 刷新失败: {e}"))?;
            Ok::<(), String>(())
        }));
    }

    for handle in handles {
        handle
            .await
            .map_err(|e| format!("下载任务异常终止: {e}"))??;
    }

    let mut out = File::create(dest)
        .await
        .map_err(|e| format!("创建目标文件失败: {e}"))?;

    for part_path in part_paths {
        let mut part = File::open(&part_path)
            .await
            .map_err(|e| format!("打开分片失败: {e}"))?;
        tokio::io::copy(&mut part, &mut out)
            .await
            .map_err(|e| format!("合并分片失败: {e}"))?;
    }

    out.flush()
        .await
        .map_err(|e| format!("刷新目标文件失败: {e}"))?;
    Ok(())
}
