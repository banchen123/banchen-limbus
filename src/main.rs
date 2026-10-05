// banchen123 の Limbus Company 汉化工具
// Rust + egui 重写版，行为对齐原 C# / Avalonia 实现

// Windows 下不弹出控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use banchen_limbus::app::{is_silent_mode, run_install_cli, App};
use banchen_limbus::{download, extract, locate, platform, theme};

/// 应用图标（512x512 PNG）。
///
/// **必须显式提供**：eframe 在没有图标时会用它自己的默认图标
/// （`load_default_egui_icon`，一个黑底白色几何图形），
/// 那会覆盖掉 .app 里配置的图标 —— 表现为「打包好的 app 显示的是 egui 的图标」。
static APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon_512.png");

fn main() -> eframe::Result<()> {
    platform::init_environment();

    let args: Vec<String> = std::env::args().collect();

    // 无窗口自检：用于在无法操作 GUI 的环境下验证核心链路
    if args.iter().any(|a| a == "--selftest") {
        std::process::exit(selftest());
    }

    // 精简模式：程序名为 Banchen123 时也走无界面流程（与文件名触发保持一致）
    if args.iter().any(|a| a == "--silent") || (is_silent_mode() && args.len() == 1) {
        std::process::exit(run_install_cli(None, None));
    }

    // 无界面安装：--install [游戏目录] [--local <汉化包.7z>]
    // 与 GUI 共用同一条安装流程，便于自动化验证与排障。
    // --local 可指定已下载的 7z 汉化包，用于离线或慢网环境。
    if let Some(pos) = args.iter().position(|a| a == "--install") {
        // 仅当紧随其后的参数不是选项时才视为游戏目录
        let path = args
            .get(pos + 1)
            .filter(|a| !a.starts_with("--"))
            .map(std::path::PathBuf::from);

        let local = args
            .iter()
            .position(|a| a == "--local")
            .and_then(|i| args.get(i + 1))
            .map(std::path::PathBuf::from);

        std::process::exit(run_install_cli(path, local));
    }

    // 解码图标；失败也不阻塞启动，只是回退到 eframe 默认图标
    let icon = eframe::icon_data::from_png_bytes(APP_ICON_PNG).ok();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([600.0, 350.0])
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_title("banchen123 の汉化工具");

    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "banchen123 の汉化工具",
        options,
        Box::new(|cc| {
            theme::install_fonts(&cc.egui_ctx);
            let app = App::new(cc);
            // 启动即后台查一次版本，让用户一进来就能看到汉化版本状态
            app.check_version();
            Ok(Box::new(app))
        }),
    )
}

/// 自检：不打开窗口，逐项验证关键功能。
/// 返回 0 表示全部通过。
fn selftest() -> i32 {
    let mut failures = 0usize;

    macro_rules! check {
        ($name:expr, $ok:expr, $detail:expr) => {{
            let ok: bool = $ok;
            let mark = if ok { "PASS" } else { "FAIL" };
            println!("[{mark}] {:<28} {}", $name, $detail);
            if !ok {
                failures += 1;
            }
        }};
    }

    println!("=== banchen-limbus 自检 ===\n");

    // 1. 内嵌字体包
    let font_len = extract::FONT_ARCHIVE.len();
    check!(
        "内嵌字体包",
        font_len == 9_625_672,
        format!("{font_len} 字节")
    );

    // 2. 平台识别
    let os = if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux/其他"
    };
    check!("平台识别", true, format!("{os}, Wine={}", platform::is_wine()));

    // 3. 系统中文字体可加载
    let font = theme::find_system_cjk_font();
    check!(
        "系统字体加载",
        font.is_some(),
        match &font {
            Some((path, len)) => format!("{path} ({:.1} MB)", *len as f64 / 1_048_576.0),
            None => "未找到可用中文字体".to_string(),
        }
    );

    // 4. 游戏定位（本机未安装属正常，只验证不崩溃）
    let found = locate::find_game(false, |_| {});
    check!(
        "游戏目录定位",
        true,
        match &found {
            Some(p) => format!("已找到: {}", p.display()),
            None => "未找到（本机未安装属正常）".to_string(),
        }
    );

    // 5. GitHub release 查询
    let agent = download::agent();
    match download::latest_release_url(&agent) {
        Ok(url) => check!("汉化包地址查询", true, url),
        Err(e) => check!("汉化包地址查询", false, e),
    }

    // 6. 汉化版本检测（复原自 LLC_MOD_Toolbox）
    let info = banchen_limbus::version::check(found.as_deref());
    check!(
        "汉化版本检测",
        info.latest.is_some(),
        format!(
            "本地={:?} 最新={:?} → {}",
            info.local.map(banchen_limbus::version::fmt_version),
            info.latest.map(banchen_limbus::version::fmt_version),
            info.summary()
        )
    );

    // 6. 临时目录可写
    let tmp = std::env::temp_dir().join("banchen-limbus");
    let writable = std::fs::create_dir_all(&tmp).is_ok()
        && std::fs::write(tmp.join(".probe"), b"ok").is_ok();
    check!("临时目录可写", writable, tmp.display().to_string());

    println!();
    if failures == 0 {
        println!("全部通过 ✅");
        0
    } else {
        println!("{failures} 项未通过 ❌");
        1
    }
}
