// 应用状态与主流程编排

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::download;
use crate::extract;
use crate::locate;
use crate::theme::Palette;
use crate::version::{self, VersionInfo};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Start,
    Settings,
    About,
}

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Page::Start => "开始",
            Page::Settings => "设置",
            Page::About => "关于",
        }
    }

    pub const ALL: [Page; 3] = [Page::Start, Page::Settings, Page::About];
}

/// 后台任务当前阶段
#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Idle,
    Locating,
    Downloading,
    Extracting,
    InstallingFont,
    Done,
    Failed,
}

impl Step {
    pub fn is_busy(self) -> bool {
        matches!(
            self,
            Step::Locating | Step::Downloading | Step::Extracting | Step::InstallingFont
        )
    }
}

/// 跨线程共享的进度信息
pub struct Progress {
    pub step: Mutex<Step>,
    pub message: Mutex<String>,
    pub downloaded: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
    /// 下载速度采样：(上次采样的字节数, 上次采样时刻)
    speed_sample: Mutex<Option<(u64, std::time::Instant)>>,
    /// 最近的下载速度（字节/秒），由 `update_speed` 刷新
    bytes_per_sec: AtomicU64,
}

impl Progress {
    fn new() -> Self {
        Self {
            step: Mutex::new(Step::Idle),
            message: Mutex::new(String::new()),
            downloaded: AtomicU64::new(0),
            total: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            speed_sample: Mutex::new(None),
            bytes_per_sec: AtomicU64::new(0),
        }
    }

    fn set_step(&self, step: Step) {
        *self.step.lock().unwrap() = step;
    }

    fn set_message(&self, msg: impl Into<String>) {
        *self.message.lock().unwrap() = msg.into();
    }

    pub fn step(&self) -> Step {
        *self.step.lock().unwrap()
    }

    pub fn message(&self) -> String {
        self.message.lock().unwrap().clone()
    }

    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return None;
        }
        let done = self.downloaded.load(Ordering::Relaxed);
        Some((done as f32 / total as f32).clamp(0.0, 1.0))
    }

    /// 开始一次新的下载统计
    fn reset_speed(&self) {
        *self.speed_sample.lock().unwrap() = Some((0, std::time::Instant::now()));
        self.bytes_per_sec.store(0, Ordering::Relaxed);
    }

    /// 刷新下载速度。
    ///
    /// 采用「固定时间窗内的平均速度」而不是瞬时差值：网速本身抖动很大，
    /// 逐帧求差会让数字乱跳，看起来像是坏了。
    fn update_speed(&self) {
        let now = std::time::Instant::now();
        let downloaded = self.downloaded.load(Ordering::Relaxed);

        let mut sample = self.speed_sample.lock().unwrap();
        match *sample {
            Some((last_bytes, last_time)) => {
                let elapsed = now.duration_since(last_time).as_secs_f32();
                // 至少累积 300ms 再更新，避免数字高频跳动
                if elapsed >= 0.3 {
                    let delta = downloaded.saturating_sub(last_bytes);
                    let bps = (delta as f32 / elapsed) as u64;
                    self.bytes_per_sec.store(bps, Ordering::Relaxed);
                    *sample = Some((downloaded, now));
                }
            }
            None => *sample = Some((downloaded, now)),
        }
    }

    /// 当前速度（字节/秒）
    pub fn speed(&self) -> u64 {
        self.bytes_per_sec.load(Ordering::Relaxed)
    }
}

/// 把字节/秒格式化成易读单位。
/// 规则按用户要求：不足 1 MB/s 时显示 KB/s。
pub fn fmt_speed(bytes_per_sec: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let v = bytes_per_sec as f64;
    if v >= MB {
        format!("{:.1} MB/s", v / MB)
    } else {
        format!("{:.0} KB/s", v / 1024.0)
    }
}

pub struct App {
    pub page: Page,
    pub dark: bool,
    pub game_path: Option<PathBuf>,
    pub status: String,
    /// 与原版「macOS 模式」开关对应
    pub macos_mode: bool,
    pub full_scan: bool,
    pub progress: Arc<Progress>,
    /// 手动指定游戏目录的输入内容
    pub manual_path: String,
    /// 是否展开「手动选择路径」输入框
    pub show_manual: bool,
    /// 汉化版本信息（本地 + 最新）。复原自 LLC_MOD_Toolbox 的版本检测。
    pub version: Arc<Mutex<VersionInfo>>,
    /// 是否正在查询版本
    pub version_checking: Arc<AtomicBool>,
    /// 后台线程定位到的游戏目录（回交给 UI 线程）
    discovered_path: Arc<Mutex<Option<PathBuf>>>,
    /// 精简模式：程序文件名为 Banchen123.exe 时自动进入
    pub silent: bool,
    /// 精简模式下是否已发起安装
    silent_started: bool,
}

impl App {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        // 按用户要求默认关闭深色模式（不跟随系统主题）
        let dark = false;

        Self {
            page: Page::Start,
            dark,
            game_path: None,
            status: "就绪".to_string(),
            macos_mode: !cfg!(target_os = "windows"),
            full_scan: false,
            progress: Arc::new(Progress::new()),
            manual_path: String::new(),
            show_manual: false,
            version: Arc::new(Mutex::new(VersionInfo::default())),
            version_checking: Arc::new(AtomicBool::new(false)),
            discovered_path: Arc::new(Mutex::new(None)),
            silent: is_silent_mode(),
            silent_started: false,
        }
    }

    /// 打开系统文件管理器选择游戏目录。
    ///
    /// 原版用的是 Avalonia 的 StorageProvider 文件夹选择框；
    /// 之前我做成让用户手填路径，这不合理 —— 目录选择就该是原生对话框。
    ///
    /// 注意 `rfd::FileDialog::pick_folder(self)` 会消耗 self，
    /// 因此这里每次新建一个，不做缓存复用。
    pub fn pick_folder(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("选择 Limbus Company 游戏根目录")
            .pick_folder()
    }

    /// 后台查询汉化版本。对应 LLC_MOD_Toolbox 的版本预检。
    ///
    /// 必须放到后台线程：查询要走一次 GitHub API，放在 UI 线程会卡住界面。
    ///
    /// 若尚未定位游戏目录，这里会先定位一次再比对版本；否则本地版本读不到，
    /// 会被误判成「未安装」。定位结果通过 `discovered_path` 回交给 UI 线程。
    pub fn check_version(&self) {
        // 已在查询中就不重复发起
        if self.version_checking.swap(true, Ordering::Relaxed) {
            return;
        }

        let known = self.game_path.clone();
        let slot = Arc::clone(&self.version);
        let flag = Arc::clone(&self.version_checking);
        let found_slot = Arc::clone(&self.discovered_path);

        std::thread::spawn(move || {
            let dir = match known {
                Some(p) if locate::is_game_dir(&p) => Some(p),
                _ => locate::find_game(false, |_| {}),
            };

            let info = version::check(dir.as_deref());
            *slot.lock().unwrap() = info;

            if let Some(d) = dir {
                *found_slot.lock().unwrap() = Some(d);
            }
            flag.store(false, Ordering::Relaxed);
        });
    }

    /// 取回后台线程定位到的游戏目录（每帧调用，取到即清空）
    fn take_discovered_path(&mut self) {
        if let Some(p) = self.discovered_path.lock().unwrap().take() {
            if self.game_path.is_none() {
                self.game_path = Some(p);
            }
        }
    }

    /// 精简模式的每帧推进：定位游戏后自动开始安装。
    ///
    /// 复原原版 `StartSilentMode` 的流程：
    ///   定位游戏 → 弹确认框 → 安装 → 弹完成框 → 退出
    /// 这里把「确认」放在界面上（原版也是自绘的弹窗），其余交给同一条安装流程。
    pub fn drive_silent(&mut self) {
        if !self.silent || self.silent_started {
            return;
        }
        // 未定位到游戏时先定位
        if self.game_path.is_none() {
            if let Some(p) = locate::find_game(true, |_| {}) {
                self.game_path = Some(p);
            }
            return;
        }
        // 定位到了就开始安装
        self.silent_started = true;
        self.start_install(true);
    }

    /// 读取当前版本信息的快照
    pub fn version_info(&self) -> VersionInfo {
        self.version.lock().unwrap().clone()
    }

    pub fn palette(&self) -> Palette {
        Palette::of(self.dark)
    }

    /// 开始「寻找游戏并安装汉化」
    pub fn start_install(&mut self, force_full_scan: bool) {
        if self.progress.step().is_busy() {
            return;
        }

        let game_path = self.game_path.clone();
        let progress = Arc::clone(&self.progress);
        let discovered = Arc::clone(&self.discovered_path);
        progress.cancel.store(false, Ordering::Relaxed);
        progress.downloaded.store(0, Ordering::Relaxed);
        progress.total.store(0, Ordering::Relaxed);
        progress.reset_speed();
        progress.set_step(Step::Locating);
        progress.set_message("正在准备...");

        std::thread::spawn(move || {
            let result = run_pipeline(game_path, force_full_scan, None, &progress, &discovered);
            match result {
                Ok(msg) => {
                    progress.set_message(msg);
                    progress.set_step(Step::Done);
                }
                Err(e) => {
                    progress.set_message(e);
                    progress.set_step(Step::Failed);
                }
            }
        });
    }

    /// 卸载汉化。
    ///
    /// 删除 `LimbusCompany_Data/Lang/LLC_zh-CN/` —— 这是汉化模组的全部内容
    /// （文本、字体、version.json 都在里面），对应 LLC_MOD_Toolbox 的
    /// UninstallService。
    ///
    /// 刻意**不动** `Lang/config.json`：那个文件还记录着游戏自身的语言偏好，
    /// 一并删掉反而会让游戏语言状态异常。游戏本体文件完全不碰。
    pub fn uninstall(&mut self) {
        let Some(dir) = self.game_path.clone() else {
            self.status = "尚未定位游戏目录，无法卸载".to_string();
            return;
        };

        let target = dir.join("LimbusCompany_Data").join("Lang").join("LLC_zh-CN");

        // 二次校验：必须是游戏目录下的那个特定文件夹，避免误删
        if !target.is_dir() {
            self.status = "没有找到已安装的汉化（LLC_zh-CN 不存在）".to_string();
            self.check_version();
            return;
        }

        match std::fs::remove_dir_all(&target) {
            Ok(()) => {
                self.status = "汉化已卸载".to_string();
                // 删除后重新查版本，界面会变回「未安装」
                self.check_version();
            }
            Err(e) => {
                self.status = format!("卸载失败: {e}");
            }
        }
    }

    /// 取消当前任务
    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
        self.progress.set_message("正在取消...");
    }

    fn poll_progress(&mut self) {
        let step = self.progress.step();
        self.status = self.progress.message();

        if step == Step::Done {
            // 完成后回到 Idle，避免重复触发
            self.progress.set_step(Step::Idle);

            // **必须重新查询版本信息**。
            //
            // 这里曾经漏掉，导致一个很别扭的现象：
            // 装完之后界面仍显示"未安装"（用的是安装前查到的版本信息），
            // 只有重启工具或手动点版本行才会刷新成"已是最新"。
            // 安装成功却显示没装，用户完全没法判断到底成没成。
            self.check_version();
        }
    }
}

/// 完整安装流程，对齐原版 FindAndInstallGame：
/// 定位游戏 → 取得汉化包（本地或下载）→ 解压 → 安装内嵌字体
///
/// `local_archive` 为 Some 时跳过网络下载，直接使用指定的本地 7z 包，
/// 便于离线、慢网或自动化验证场景。
fn run_pipeline(
    known_path: Option<PathBuf>,
    force_full_scan: bool,
    local_archive: Option<PathBuf>,
    progress: &Arc<Progress>,
    discovered: &Arc<Mutex<Option<PathBuf>>>,
) -> Result<String, String> {
    // 1. 定位游戏
    let game_dir = match known_path {
        Some(p) if locate::is_game_dir(&p) => p,
        _ => {
            progress.set_step(Step::Locating);
            let p = Arc::clone(progress);
            locate::find_game(force_full_scan, move |msg| p.set_message(msg)).ok_or_else(|| {
                "未找到 LimbusCompany.exe，请尝试「强力寻找」或手动选择路径".to_string()
            })?
        }
    };

    // **把定位结果回交给界面**。
    //
    // 这里曾经漏掉，造成一个很误导的现象：自动定位安装成功后，
    // App 里的 game_path 仍是 None，于是紧接着的版本检测读不到本地
    // version.json，界面显示"未安装" —— 明明刚刚装好。
    // 下次启动工具时因为重新定位到了路径，才显示"安装完成"。
    *discovered.lock().unwrap() = Some(game_dir.clone());

    if progress.cancel.load(Ordering::Relaxed) {
        return Err("已取消".to_string());
    }

    // ---- 版本预检：已是最新则不再重复下载 ----
    // 复原自 LLC_MOD_Toolbox 的 CreateInstallPlanAsync：
    // 原项目会比对本地 version.json 与最新 tag，只有落后才下载汉化包。
    // 用户显式指定本地包时跳过该判断（那是明确的「用这个包安装」意图）。
    if local_archive.is_none() {
        progress.set_message("正在检查汉化版本...");
        let vinfo = version::check(Some(&game_dir));
        if vinfo.status() == version::Status::UpToDate {
            // 字体缺失时仍需补装字体，否则可以直接结束
            let font_ok = game_dir
                .join("LimbusCompany_Data/Lang/LLC_zh-CN/Font/Context/ChineseFont.ttf")
                .is_file();
            if font_ok {
                return Ok(format!(
                    "已是最新版本 {}，无需更新",
                    vinfo
                        .local
                        .map(version::fmt_version)
                        .unwrap_or_else(|| "".to_string())
                ));
            }
            progress.set_message("汉化已是最新，正在补装字体...");
        }
    }

    // 2. 取得汉化包：优先使用调用方提供的本地包（离线/慢网场景），
    //    否则查询最新 release 并多线程下载。
    let (temp_archive, downloaded_archive) = match local_archive {
        Some(p) => {
            if !p.is_file() {
                return Err(format!("本地汉化包不存在: {}", p.display()));
            }
            progress.set_message("使用本地汉化包...");
            (p, false)
        }
        None => {
            progress.set_step(Step::Downloading);
            progress.set_message("正在获取汉化包下载链接...");
            let agent = download::agent();
            let url = download::latest_release_url(&agent)?;

            let file_name = url
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("LimbusLocalize.7z")
                .to_string();

            let temp_archive = std::env::temp_dir()
                .join("banchen-limbus")
                .join(format!("{}_{}", random_hex(8), file_name));
            if let Some(parent) = temp_archive.parent() {
                let _ = std::fs::create_dir_all(parent);
            }

            // 3. 多线程下载
            progress.set_message("正在下载汉化包...");
            {
                let p = Arc::clone(progress);
                // 取消标志：外层点「取消」时由桥接线程置位。
                let cancel = Arc::new(AtomicBool::new(false));
                let cancel_for_bridge = Arc::clone(&cancel);
                let outer = Arc::clone(progress);

                std::thread::scope(|scope| {
                    // 桥接线程：把 Progress.cancel 转发到下载线程的取消标志
                    scope.spawn(|| {
                        while !cancel_for_bridge.load(Ordering::Relaxed) {
                            if outer.cancel.load(Ordering::Relaxed) {
                                cancel_for_bridge.store(true, Ordering::Relaxed);
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(50));
                        }
                    });

                    let done = Arc::new(AtomicU64::new(0));
                    let total = Arc::new(AtomicU64::new(0));
                    let result = download::download_multithreaded(
                        &agent,
                        &url,
                        &temp_archive,
                        10,
                        Arc::clone(&cancel),
                        done,
                        total,
                        move |d, t| {
                            p.downloaded.store(d, Ordering::Relaxed);
                            p.total.store(t, Ordering::Relaxed);
                        },
                    );

                    // 通知桥接线程收尾，scope 会在此处 join，不会残留线程
                    cancel.store(true, Ordering::Relaxed);
                    result.map_err(|e| e.to_string())
                })?;
            }

            (temp_archive, true)
        }
    };

    if progress.cancel.load(Ordering::Relaxed) {
        if downloaded_archive {
            let _ = std::fs::remove_file(&temp_archive);
        }
        return Err("已取消".to_string());
    }

    // ---- 下载完整性校验 ----
    // 7z/zip 库遇到**不完整或损坏的压缩包不会报错**，只会解出部分文件 ——
    // 表现出来就是"下载完了、路径也出现了，但汉化没装上"。
    // 所以必须在解压前把完整性检查做掉，宁可报错也不要静默解出半个包。
    if downloaded_archive {
        extract::verify_archive(&temp_archive)?;
    }

    // 4. 解压汉化包
    progress.set_step(Step::Extracting);
    {
        let p = Arc::clone(progress);
        extract::extract_auto(&temp_archive, &game_dir, move |msg| p.set_message(msg))?;
    }
    // 核对解压结果：Rust 库会静默漏文件，必须显式检查
    extract::verify_extract_result(&temp_archive, &game_dir)?;
    // 只清理自己下载的临时包，用户提供的本地包要保留
    if downloaded_archive {
        let _ = std::fs::remove_file(&temp_archive);
    }

    // 5. 安装内嵌字体
    progress.set_step(Step::InstallingFont);
    {
        let p = Arc::clone(progress);
        extract::install_embedded_font(&game_dir, move |msg| p.set_message(msg))?;
    }

    // 6. 把游戏语言指向汉化目录
    //    对应 LLC_MOD_Toolbox 的 WriteLCBLangConfig。游戏按这个字段
    //    决定加载哪个语言目录，不写的话可能仍在读旧语言。
    progress.set_message("正在设置游戏语言...");
    extract::write_lang_config(&game_dir, "LLC_zh-CN")?;

    Ok(format!("汉化及字体安装完成！游戏目录: {}", game_dir.display()))
}

impl eframe::App for App {
    /// 关键：覆盖默认清屏色，否则窗口无法真正透明。
    ///
    /// eframe 的默认实现返回 `(12,12,12,180)` —— 一个不透明的深灰色，
    /// 会把整个窗口刷成灰底，使得 `with_transparent(true)` 形同虚设，
    /// 内容区圆角外侧永远是一片灰而不是桌面。
    ///
    /// 返回全 0 即可完全透明。egui 使用预乘 alpha 混合
    /// （glBlendFunc(ONE, ONE_MINUS_SRC_ALPHA)），因此这里必须是
    /// 预乘后的值，即 alpha 为 0 时 RGB 也应为 0。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    /// eframe 0.35 起，每帧分为 logic（不可绘制）与 ui 两个阶段
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_progress();
        self.take_discovered_path();
        if self.progress.step() == Step::Downloading {
            self.progress.update_speed();
        }

        // 后台任务进行中需要持续重绘
        if self.progress.step().is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let palette = self.palette();
        crate::ui::draw(ui, self, &palette);
    }
}

/// 无界面安装：供 `--install [路径]` 使用。
///
/// 与 GUI 走的是同一条 `run_pipeline`，因此可用于自动化验证与排障。
/// 返回进程退出码。
pub fn run_install_cli(path: Option<PathBuf>, local_archive: Option<PathBuf>) -> i32 {
    let progress = Arc::new(Progress::new());

    // 主线程负责把进度打印到 stdout。
    // 用独立的 finished 标志收尾，避免依赖 step 的时序（run_pipeline 尚未
    // 开始时 step 仍为 Idle，若据此退出会导致一行进度都打不出来）。
    let finished = Arc::new(AtomicBool::new(false));
    let printer = {
        let p = Arc::clone(&progress);
        let finished = Arc::clone(&finished);
        std::thread::spawn(move || {
            let mut last = String::new();
            while !finished.load(Ordering::Relaxed) {
                let msg = p.message();
                if !msg.is_empty() && msg != last {
                    println!("{msg}");
                    last = msg;
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
        })
    };

    let discovered: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let result = run_pipeline(path, false, local_archive, &progress, &discovered);
    finished.store(true, Ordering::Relaxed);
    let _ = printer.join();

    match result {
        Ok(summary) => {
            println!("{summary}");
            0
        }
        Err(e) => {
            eprintln!("安装失败: {e}");
            1
        }
    }
}

/// 生成 8 位十六进制随机串（不引入 rand 依赖，保持体积）
pub fn random_hex(len: usize) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let mut seed = nanos ^ (pid << 32) ^ (nanos.rotate_left(17));
    let digits = b"0123456789abcdef";
    let mut out = String::with_capacity(len);
    for _ in 0..len {
        // xorshift
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.push(digits[(seed % 16) as usize] as char);
    }
    out
}

/// 是否应进入精简模式。
///
/// 复原原版的触发方式：**看程序文件名**。
/// 把可执行文件改名成 `Banchen123.exe`（Windows）或 `Banchen123`（其它平台），
/// 启动后就不显示主界面，直接进入自动安装流程。
///
/// 注意：判断用的名字**必须与正常发行的可执行文件名不同**。
/// 曾经踩过坑：macOS 的 .app 里可执行文件叫 `banchen123`，
/// 与这个触发名撞车，结果正常启动的 GUI 被误判成精简模式 ——
/// 表现就是「双击 app 打不开」，其实是它跑完自动安装就退出了。
/// 因此发行时内部可执行文件统一用 `banchen-limbus`。
pub fn is_silent_mode() -> bool {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let stem = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // 同时兼容带与不带扩展名的写法
    stem == "banchen123"
}
