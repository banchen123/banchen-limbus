// 集成测试：多线程分块下载（本地 Range 服务器）
//
// 这里直接调用 src/download.rs 中的真实实现，
// 由 tests/range_server.py 提供一个支持 Range 的本地 HTTP 服务。
// 不依赖外网，因此可以在任何环境下稳定运行。
//
// 验证点：
//   1. 4 线程分块下载得到的文件与源文件逐字节一致
//   2. 单线程下载路径同样正确
//   3. 能正确跟随 302 重定向（模拟 GitHub 资产跳转）

use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 测试数据大小：8MB，确保会被切成多个不等长分片
const TEST_SIZE: usize = 8 * 1024 * 1024 + 12345;

struct ServerGuard(Child);

impl Drop for ServerGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// 启动本地 Range 服务器
fn start_server(file: &std::path::Path, port: u16, redirect: bool) -> ServerGuard {
    start_server_opts(file, port, redirect, None)
}

/// 启动本地 Range 服务器，可指定限速（字节/次，用于慢速链路测试）
fn start_server_opts(
    file: &std::path::Path,
    port: u16,
    redirect: bool,
    throttle: Option<usize>,
) -> ServerGuard {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/range_server.py");

    let mut cmd = Command::new("python3");
    cmd.arg(script)
        .arg(file)
        .arg(port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if redirect {
        cmd.arg("--redirect");
    }
    if let Some(t) = throttle {
        cmd.arg(format!("--throttle={t}"));
    }

    let child = cmd.spawn().expect("无法启动测试用 HTTP 服务器");
    let guard = ServerGuard(child);

    // 等待端口就绪
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return guard;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    panic!("测试服务器未能在 10 秒内就绪");
}

/// 生成确定性的测试数据（用简单 LCG，避免引入 rand 依赖）
fn make_test_data(len: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(len);
    let mut x: u64 = 0x2545F4914F6CDD1D;
    for _ in 0..len {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        v.push((x >> 33) as u8);
    }
    v
}

fn run_case(threads: usize, redirect: bool, tag: &str) {
    let dir = std::env::temp_dir().join(format!("banchen-dltest-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let src = dir.join("source.bin");
    let data = make_test_data(TEST_SIZE);
    std::fs::write(&src, &data).unwrap();

    let port = 8790 + threads as u16 + if redirect { 100 } else { 0 };
    let _server = start_server(&src, port, redirect);

    let url = format!("http://127.0.0.1:{port}/file");
    let dest = dir.join("downloaded.bin");

    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(0));
    let total_seen = Arc::clone(&total);

    let agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .build()
        .into();

    banchen_limbus::download::download_multithreaded(
        &agent,
        &url,
        &dest,
        threads,
        cancel,
        done,
        total,
        |_d, _t| {},
    )
    .unwrap_or_else(|e| panic!("[{tag}] 下载失败: {e}"));

    let got = std::fs::read(&dest).unwrap();
    assert_eq!(
        got.len(),
        data.len(),
        "[{tag}] 下载文件大小不符: {} vs {}",
        got.len(),
        data.len()
    );
    assert!(got == data, "[{tag}] 下载内容与源文件不一致");

    // 分片文件应已清理干净
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("part"))
        .collect();
    assert!(leftovers.is_empty(), "[{tag}] 存在未清理的分片文件");

    println!(
        "[{tag}] OK  线程={threads}  重定向={redirect}  大小={}  探测总长={}",
        got.len(),
        total_seen.load(std::sync::atomic::Ordering::Relaxed)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn single_thread_download_is_correct() {
    run_case(1, false, "single");
}

#[test]
fn four_thread_download_is_correct() {
    run_case(4, false, "four");
}

#[test]
fn ten_thread_download_is_correct() {
    run_case(10, false, "ten");
}

#[test]
fn download_follows_redirect() {
    run_case(4, true, "redirect");
}

/// 取消必须真的让下载停下来。
///
/// 回归自「取消按钮感觉没作用」：原来只在分片开始前查一次取消标志，
/// 一个分片要跑很久，点了取消要等很久才有反应。
#[test]
fn cancel_stops_download_quickly() {
    use std::sync::atomic::Ordering;

    let dir = std::env::temp_dir().join("banchen-cancel-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 用较大的文件，保证下载还在进行时我们就有机会发出取消
    let src = dir.join("big.bin");
    let data = make_test_data(8 * 1024 * 1024);
    std::fs::write(&src, &data).unwrap();

    // 限速：每次只写 32KB 并 sleep，保证下载持续足够久，取消才有意义
    let port = 8899;
    let _server = start_server_opts(&src, port, false, Some(32 * 1024));
    let url = format!("http://127.0.0.1:{port}/file");
    let dest = dir.join("out.bin");

    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(0));

    let agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .build()
        .into();

    let cancel_for_thread = Arc::clone(&cancel);
    std::thread::spawn(move || {
        // 稍等片刻再取消，确保下载已经开始
        std::thread::sleep(Duration::from_millis(30));
        cancel_for_thread.store(true, Ordering::Relaxed);
    });

    let started = Instant::now();
    let result = banchen_limbus::download::download_multithreaded(
        &agent, &url, &dest, 4, cancel, done, total, |_d, _t| {},
    );
    let elapsed = started.elapsed();

    assert!(result.is_err(), "取消后下载应当返回错误而不是成功");
    let msg = format!("{:?}", result.unwrap_err());
    assert!(
        msg.contains("取消") || msg.contains("Cancel"),
        "错误信息应表明是被取消，实际: {msg}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "取消响应过慢（{elapsed:?}），说明取消标志没有及时生效"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
