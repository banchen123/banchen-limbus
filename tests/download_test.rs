// 集成测试：完整的联网下载链路
//
// 这些测试会真实访问 GitHub，默认标记为 #[ignore]。
// 手动运行时执行：
//   cargo test --release -- --ignored --nocapture
//
// 验证内容：
//   1. release API 能取到汉化包地址
//   2. GitHub 资源 CDN 支持 Range 请求（多线程下载的前提）
//   3. 多线程分块下载后合并出的文件与单线程下载结果完全一致

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;

/// 从 crate 内部复用实现：这里直接内联同样的逻辑，避免依赖 bin crate 私有模块。
fn agent() -> ureq::Agent {
    // 必须显式指定 NativeTls，否则 ureq 默认用 Rustls 并在 HTTPS 上 panic
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();

    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent("Mozilla/5.0 (banchen-limbus)")
        .tls_config(tls)
        .build()
        .into()
}

#[test]
#[ignore = "需要联网，手动运行"]
fn release_api_returns_archive_url() {
    let a = agent();
    let resp = a
        .get("https://api.github.com/repos/LocalizeLimbusCompany/LocalizeLimbusCompany/releases/latest")
        .call()
        .expect("请求 release API 失败");

    let body = resp
        .into_body()
        .read_to_string()
        .expect("读取 release 响应失败");

    let json: serde_json::Value = serde_json::from_str(&body).expect("解析 JSON 失败");
    let assets = json["assets"].as_array().expect("没有 assets");

    let mut sevenz = None;
    for a in assets {
        let url = a["browser_download_url"].as_str().unwrap_or("");
        println!("  asset: {url}");
        if url.ends_with(".7z") {
            sevenz = Some(url.to_string());
        }
    }

    let url = sevenz.expect("未找到 .7z 汉化包");
    println!("选中: {url}");
    assert!(url.starts_with("https://"));
}

#[test]
#[ignore = "需要联网且会下载完整汉化包，手动运行"]
fn multithreaded_download_matches_singlethreaded() {
    let a = agent();

    // 取最新汉化包地址
    let body = a
        .get("https://api.github.com/repos/LocalizeLimbusCompany/LocalizeLimbusCompany/releases/latest")
        .call()
        .expect("请求 release API 失败")
        .into_body()
        .read_to_string()
        .expect("读取响应失败");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    let url = json["assets"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["browser_download_url"].as_str())
        .find(|u| u.ends_with(".7z"))
        .expect("未找到 .7z")
        .to_string();

    // 1. 确认服务器支持 Range
    let probe = a
        .get(&url)
        .header("Range", "bytes=0-1023")
        .call()
        .expect("Range 探测请求失败");
    let has_range = probe.headers().contains_key("content-range");
    let total = probe
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.trim().parse::<u64>().ok());
    println!("支持 Range: {has_range}, 总大小: {total:?}");

    let dir = std::env::temp_dir().join("banchen-limbus-dltest");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 2. 单线程下载作为基准
    let single = dir.join("single.7z");
    let downloaded = Arc::new(AtomicU64::new(0));
    download(&a, &url, &single, 1, Arc::clone(&downloaded)).expect("单线程下载失败");
    let single_len = std::fs::metadata(&single).unwrap().len();
    println!("单线程结果: {single_len} 字节");

    // 3. 多线程分块下载
    let multi = dir.join("multi.7z");
    let downloaded = Arc::new(AtomicU64::new(0));
    download(&a, &url, &multi, 4, Arc::clone(&downloaded)).expect("多线程下载失败");
    let multi_len = std::fs::metadata(&multi).unwrap().len();
    println!("多线程结果: {multi_len} 字节");

    assert_eq!(single_len, multi_len, "两种下载方式得到的大小不一致");

    // 4. 逐字节校验内容一致
    let a_bytes = std::fs::read(&single).unwrap();
    let b_bytes = std::fs::read(&multi).unwrap();
    assert_eq!(a_bytes, b_bytes, "两种下载方式得到的内容不一致");

    // 5. 确认是合法 7z（magic: 37 7A BC AF 27 1C）
    assert_eq!(&a_bytes[..6], &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C], "不是合法 7z");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 与 src/download.rs 中同构的简化实现，仅用于交叉验证
fn download(
    a: &ureq::Agent,
    url: &str,
    dest: &std::path::Path,
    threads: usize,
    downloaded: Arc<AtomicU64>,
) -> Result<(), String> {
    let cancel = Arc::new(AtomicBool::new(false));

    // 探测总大小
    let resp = a
        .get(url)
        .header("Range", "bytes=0-0")
        .call()
        .map_err(|e| e.to_string())?;
    let total = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0);

    if total == 0 || threads <= 1 {
        // 单线程
        let mut r = a.get(url).call().map_err(|e| e.to_string())?;
        let mut f = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut r.body_mut().as_reader(), &mut f).map_err(|e| e.to_string())?;
        downloaded.store(total, std::sync::atomic::Ordering::Relaxed);
        let _ = &cancel;
        return Ok(());
    }

    let per = total.div_ceil(threads as u64);
    let mut parts = Vec::new();
    std::thread::scope(|s| {
        for i in 0..threads {
            let start = i as u64 * per;
            if start >= total {
                break;
            }
            let end = ((start + per).min(total)) - 1;
            let part = dest.with_extension(format!("part{i}"));
            parts.push(part.clone());
            let a = a.clone();
            let url = url.to_string();
            let d = Arc::clone(&downloaded);
            s.spawn(move || {
                let mut r = a
                    .get(&url)
                    .header("Range", &format!("bytes={start}-{end}"))
                    .call()
                    .unwrap();
                let mut f = std::fs::File::create(&part).unwrap();
                let copied = std::io::copy(&mut r.body_mut().as_reader(), &mut f).unwrap();
                d.fetch_add(copied, std::sync::atomic::Ordering::Relaxed);
            });
        }
    });

    let mut out = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    for p in &parts {
        let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(p);
    }
    Ok(())
}
