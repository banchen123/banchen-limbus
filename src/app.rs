use crate::config::AppConfig;
use crate::downloader::{self, DownloadProgress};
use crate::game_finder;
use crate::installer::{self, LocalInstallStatus};
use crate::nodes::{self, PingResult};
use crate::theme;
use iced::font::Weight;
use iced::widget::{
    button, column, container, mouse_area, progress_bar, row, scrollable, text, Space,
};
use iced::{window, Alignment, Element, Length, Subscription, Task, Theme};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Settings,
    About,
}

impl Page {
    const ALL: [Page; 3] = [Page::Home, Page::Settings, Page::About];

    fn label(self) -> &'static str {
        match self {
            Page::Home => "主页",
            Page::Settings => "设置",
            Page::About => "关于",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Navigate(Page),
    DragWindow,
    CloseWindow,
    // 启动时自动检测
    StartupDetectDone(Option<PathBuf>),
    StartAutoFlow(bool),
    AutoSearchDone(Option<PathBuf>, bool),
    FolderPicked(Option<PathBuf>, bool),
    LatestVersionChecked(Result<String, String>),
    TickProgress,
    InstallFinished(Result<(String, LocalInstallStatus), String>),
    SelectNode(String),
    PingAllNodes,
    NodePinged(String, PingResult),
}

struct SpeedTracker {
    last_time: Instant,
    last_bytes: u64,
    smoothed_bps: f64,
}

impl SpeedTracker {
    fn new() -> Self {
        Self {
            last_time: Instant::now(),
            last_bytes: 0,
            smoothed_bps: 0.0,
        }
    }

    fn reset(&mut self) {
        self.last_time = Instant::now();
        self.last_bytes = 0;
        self.smoothed_bps = 0.0;
    }

    fn update(&mut self, current_bytes: u64) -> f64 {
        let now = Instant::now();
        let dt = now.duration_since(self.last_time).as_secs_f64();
        if dt >= 0.08 {
            let delta = current_bytes.saturating_sub(self.last_bytes) as f64;
            let inst = delta / dt;
            if self.smoothed_bps <= 0.0 {
                self.smoothed_bps = inst;
            } else {
                self.smoothed_bps = self.smoothed_bps * 0.65 + inst * 0.35;
            }
            self.last_time = now;
            self.last_bytes = current_bytes;
        }
        self.smoothed_bps
    }
}

fn format_speed(bps: f64) -> String {
    if bps <= 1.0 {
        "-- KB/s".to_string()
    } else if bps >= 1024.0 * 1024.0 {
        format!("{:.2} MB/s", bps / 1024.0 / 1024.0)
    } else {
        format!("{:.0} KB/s", bps / 1024.0)
    }
}

fn format_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
}

#[derive(Debug, Default)]
struct SharedDownloadState {
    phase: String,
    downloaded: u64,
    total: u64,
}

pub struct App {
    page: Page,
    config: AppConfig,
    local_status: Option<LocalInstallStatus>,
    latest_version: Option<String>,
    status: String,
    busy: bool,
    progress: f32,
    speed_text: String,
    bytes_text: String,
    speed_tracker: SpeedTracker,
    shared_state: Arc<Mutex<SharedDownloadState>>,
    node_pings: HashMap<String, PingResult>,
    pinging: bool,
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let mut config = AppConfig::load();

        // 先校验已保存的游戏路径是否依然有效
        let saved_valid = config
            .game_path
            .as_deref()
            .is_some_and(|p| game_finder::is_valid_game_dir(&PathBuf::from(p)));

        if !saved_valid {
            config.game_path = None;
        }

        let local_status = config.game_path.as_ref().map(|p| {
            let path = PathBuf::from(p);
            installer::inspect_local_status(&path)
        });

        let status = match &local_status {
            Some(st) => Self::describe_local_status(st),
            None => "正在自动检测游戏目录...".to_string(),
        };

        let mut app = Self {
            page: Page::Home,
            config,
            local_status,
            latest_version: None,
            status,
            busy: false,
            progress: 0.0,
            speed_text: String::new(),
            bytes_text: String::new(),
            speed_tracker: SpeedTracker::new(),
            shared_state: Arc::new(Mutex::new(SharedDownloadState::default())),
            node_pings: HashMap::new(),
            pinging: false,
        };

        let mut tasks = vec![app.spawn_version_check()];
        if !saved_valid {
            tasks.push(Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        game_finder::find_game_standard()
                            .or_else(game_finder::find_game_full_scan)
                    })
                    .await
                    .ok()
                    .flatten()
                },
                Message::StartupDetectDone,
            ));
        }
        (app, Task::batch(tasks))
    }

    fn describe_local_status(st: &LocalInstallStatus) -> String {
        match &st.mod_version {
            Some(v) => {
                let font_hint = if st.using_backup_font {
                    "自定义字体"
                } else if st.font_installed {
                    "字体已安装"
                } else {
                    "缺少字体"
                };
                format!("检测到已有汉化 v{v} · {font_hint}")
            }
            None if st.font_installed => "未安装汉化（检测到字体）".to_string(),
            None => "已找到游戏，尚未安装汉化".to_string(),
        }
    }

    pub fn theme(&self) -> Theme {
        theme::iced_theme()
    }

    pub fn style(&self, t: &Theme) -> iced::theme::Style {
        theme::app_style(t)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if self.busy {
            iced::time::every(std::time::Duration::from_millis(120))
                .map(|_| Message::TickProgress)
        } else {
            Subscription::none()
        }
    }

    fn spawn_version_check(&mut self) -> Task<Message> {
        let Some(node) = self.config.active_node().cloned() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let client = nodes::build_http_client()?;
                let release = nodes::resolve_release(&client, &node).await?;
                Ok::<String, String>(release.version)
            },
            Message::LatestVersionChecked,
        )
    }

    fn refresh_local_status(&mut self) {
        self.local_status = self.config.game_path.as_ref().and_then(|p| {
            let path = PathBuf::from(p);
            game_finder::is_valid_game_dir(&path).then(|| installer::inspect_local_status(&path))
        });
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Navigate(page) => {
                self.page = page;
                Task::none()
            }

            Message::DragWindow => window::oldest().and_then(window::drag),

            Message::CloseWindow => window::oldest().and_then(window::close),

            Message::StartupDetectDone(Some(path)) => {
                let p = path.to_string_lossy().to_string();
                self.config.game_path = Some(p);
                let _ = self.config.save();
                self.refresh_local_status();
                if let Some(ref st) = self.local_status {
                    self.status = match &self.latest_version {
                        Some(lat) => {
                            if installer::is_update_available(st, lat) {
                                match &st.mod_version {
                                    Some(v) => format!("已有汉化 v{v} · 发现新版本 {lat}"),
                                    None => format!("未安装汉化 · 最新版本 {lat}"),
                                }
                            } else {
                                format!("已是最新 {lat}")
                            }
                        }
                        None => Self::describe_local_status(st),
                    };
                }
                Task::none()
            }

            Message::StartupDetectDone(None) => {
                self.status = "未检测到游戏目录，点击安装后可手动选择".to_string();
                Task::none()
            }

            Message::StartAutoFlow(force_reinstall) => {
                if self.busy {
                    return Task::none();
                }

                if let Some(ref p) = self.config.game_path {
                    let path = PathBuf::from(p);
                    if game_finder::is_valid_game_dir(&path) {
                        return self.start_install_task(path, force_reinstall);
                    }
                }

                self.busy = true;
                self.progress = 0.0;
                self.speed_text.clear();
                self.bytes_text.clear();
                self.status = "正在查找游戏...".to_string();
                if let Ok(mut g) = self.shared_state.lock() {
                    g.phase = self.status.clone();
                    g.downloaded = 0;
                    g.total = 0;
                }

                Task::perform(
                    async move {
                        let found = tokio::task::spawn_blocking(|| {
                            game_finder::find_game_standard()
                                .or_else(game_finder::find_game_full_scan)
                        })
                        .await
                        .ok()
                        .flatten();
                        (found, force_reinstall)
                    },
                    |(found, force)| Message::AutoSearchDone(found, force),
                )
            }

            Message::AutoSearchDone(Some(path), force_reinstall) => {
                let p = path.to_string_lossy().to_string();
                self.config.game_path = Some(p);
                let _ = self.config.save();
                self.refresh_local_status();
                self.busy = false;
                self.start_install_task(path, force_reinstall)
            }

            Message::AutoSearchDone(None, force_reinstall) => {
                self.busy = false;
                self.status = "请手动选择游戏目录".to_string();
                Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title("选择 Limbus Company 游戏根目录")
                            .pick_folder()
                            .await;
                        (handle.map(|h| h.path().to_path_buf()), force_reinstall)
                    },
                    |(picked, force)| Message::FolderPicked(picked, force),
                )
            }

            Message::FolderPicked(Some(path), force_reinstall) => {
                if game_finder::is_valid_game_dir(&path) {
                    let p = path.to_string_lossy().to_string();
                    self.config.game_path = Some(p);
                    let _ = self.config.save();
                    self.refresh_local_status();
                    self.start_install_task(path, force_reinstall)
                } else {
                    self.status = "未检测到 LimbusCompany.exe".to_string();
                    Task::none()
                }
            }

            Message::FolderPicked(None, _) => {
                self.status = "已取消".to_string();
                Task::none()
            }

            Message::LatestVersionChecked(res) => {
                if let Ok(ver) = res {
                    self.latest_version = Some(ver.clone());
                    if let Some(ref st) = self.local_status {
                        if installer::is_update_available(st, &ver) {
                            self.status = match &st.mod_version {
                                Some(v) => format!("已有汉化 v{v} · 发现新版本 {ver}"),
                                None => format!("未安装汉化 · 最新版本 {ver}"),
                            };
                        } else {
                            self.status = format!("已是最新 {ver}");
                        }
                    }
                }
                Task::none()
            }

            Message::TickProgress => {
                if let Ok(guard) = self.shared_state.lock() {
                    let bps = self.speed_tracker.update(guard.downloaded);
                    if guard.total > 0 {
                        let p = DownloadProgress {
                            downloaded: guard.downloaded,
                            total: guard.total,
                        };
                        self.progress = p.ratio();
                        self.speed_text = format_speed(bps);
                        self.bytes_text = format!(
                            "{} / {}",
                            format_mb(guard.downloaded),
                            format_mb(guard.total)
                        );
                    } else if guard.downloaded > 0 {
                        self.speed_text = format_speed(bps);
                        self.bytes_text = format_mb(guard.downloaded);
                    }
                    if !guard.phase.is_empty() {
                        self.status = guard.phase.clone();
                    }
                }
                Task::none()
            }

            Message::InstallFinished(res) => {
                self.busy = false;
                self.speed_text.clear();
                self.bytes_text.clear();
                if let Ok(mut guard) = self.shared_state.lock() {
                    *guard = SharedDownloadState::default();
                }
                match res {
                    Ok((msg, updated_status)) => {
                        self.local_status = Some(updated_status);
                        self.progress = 1.0;
                        self.status = msg;
                    }
                    Err(err) => {
                        self.progress = 0.0;
                        self.status = format!("失败：{err}");
                    }
                }
                Task::none()
            }

            Message::SelectNode(id) => {
                self.config.active_node_id = id;
                let _ = self.config.save();
                self.latest_version = None;
                self.spawn_version_check()
            }

            Message::PingAllNodes => {
                if self.pinging {
                    return Task::none();
                }
                self.pinging = true;
                self.node_pings.clear();
                let nodes = self.config.nodes.clone();
                let tasks: Vec<Task<Message>> = nodes
                    .into_iter()
                    .map(|node| {
                        let id = node.id.clone();
                        Task::perform(
                            async move { (id, nodes::ping_node(&node).await) },
                            |(id, res)| Message::NodePinged(id, res),
                        )
                    })
                    .collect();
                Task::batch(tasks)
            }

            Message::NodePinged(id, res) => {
                self.node_pings.insert(id, res);
                if self.node_pings.len() >= self.config.nodes.len() {
                    self.pinging = false;
                }
                Task::none()
            }
        }
    }

    fn start_install_task(&mut self, game_path: PathBuf, force_reinstall: bool) -> Task<Message> {
        let Some(node) = self.config.active_node().cloned() else {
            self.status = "没有可用节点".to_string();
            return Task::none();
        };

        self.busy = true;
        self.progress = 0.0;
        self.speed_text = "-- KB/s".to_string();
        self.bytes_text.clear();
        self.speed_tracker.reset();
        self.status = "正在检测版本...".to_string();

        let threads = self.config.download_threads;
        let shared = Arc::clone(&self.shared_state);

        if let Ok(mut guard) = shared.lock() {
            guard.phase = self.status.clone();
            guard.downloaded = 0;
            guard.total = 0;
        }

        Task::perform(
            async move {
                let client = nodes::build_http_client()?;
                let local_before = installer::inspect_local_status(&game_path);

                let release = nodes::resolve_release(&client, &node).await?;
                let need_mod =
                    force_reinstall || installer::is_update_available(&local_before, &release.version);
                let need_font = !local_before.font_installed || force_reinstall;

                if !need_mod && !need_font {
                    let _ = installer::write_lcb_lang_config(&game_path, "LLC_zh-CN");
                    let after = installer::inspect_local_status(&game_path);
                    return Ok((format!("已是最新 {}", release.version), after));
                }

                if need_font {
                    if let Ok(mut g) = shared.lock() {
                        g.phase = "正在下载字体...".to_string();
                        g.downloaded = 0;
                        g.total = 0;
                    }

                    let font_url = release
                        .font_url
                        .clone()
                        .unwrap_or_else(|| nodes::OFFICIAL_FONT_URL.to_string());
                    let temp_font = std::env::temp_dir()
                        .join(format!("banchen_font_{}.7z", std::process::id()));
                    let shared_font = Arc::clone(&shared);
                    downloader::download_file(
                        &client,
                        &font_url,
                        &temp_font,
                        threads,
                        move |p: DownloadProgress| {
                            if let Ok(mut g) = shared_font.lock() {
                                g.downloaded = p.downloaded;
                                g.total = p.total;
                            }
                        },
                    )
                    .await?;
                    if let Ok(mut g) = shared.lock() {
                        g.phase = "正在解压字体...".to_string();
                    }
                    let gp = game_path.clone();
                    let tf = temp_font.clone();
                    tokio::task::spawn_blocking(move || {
                        let r = installer::extract_archive(&tf, &gp);
                        let _ = std::fs::remove_file(&tf);
                        r
                    })
                    .await
                    .map_err(|e| format!("字体解压异常: {e}"))??;
                }

                if need_mod {
                    if let Ok(mut g) = shared.lock() {
                        g.phase = format!("正在下载 {}...", release.version);
                        g.downloaded = 0;
                        g.total = 0;
                    }

                    let temp_archive = std::env::temp_dir().join(format!(
                        "banchen_{}_{}",
                        std::process::id(),
                        release.file_name
                    ));

                    let shared_dl = Arc::clone(&shared);
                    downloader::download_file(
                        &client,
                        &release.download_url,
                        &temp_archive,
                        threads,
                        move |p: DownloadProgress| {
                            if let Ok(mut g) = shared_dl.lock() {
                                g.downloaded = p.downloaded;
                                g.total = p.total;
                            }
                        },
                    )
                    .await?;

                    if let Ok(mut g) = shared.lock() {
                        g.phase = "正在解压...".to_string();
                    }

                    let gp = game_path.clone();
                    let ta = temp_archive.clone();
                    tokio::task::spawn_blocking(move || {
                        let r = installer::extract_archive(&ta, &gp);
                        let _ = std::fs::remove_file(&ta);
                        r
                    })
                    .await
                    .map_err(|e| format!("解压异常: {e}"))??;
                }

                let _ = installer::write_lcb_lang_config(&game_path, "LLC_zh-CN");
                let after = installer::inspect_local_status(&game_path);
                Ok((format!("安装完成 {}", release.version), after))
            },
            Message::InstallFinished,
        )
    }

    pub fn view(&self) -> Element<'_, Message> {
        let semibold = theme::font_with_weight(Weight::Semibold);
        let medium = theme::font_with_weight(Weight::Medium);

        // 左侧 3 个独立悬浮按钮（纯实色圆角，零描边、零外泄阴影）
        let nav_buttons = Page::ALL.into_iter().fold(
            column![].spacing(12).width(Length::Fixed(96.0)),
            |col, p| {
                let active = self.page == p;
                let btn = button(
                    container(
                        text(p.label())
                            .size(14)
                            .font(if active { semibold } else { medium }),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                )
                .width(Length::Fill)
                .padding([13, 10])
                .style(theme::floating_nav_button_style(active))
                .on_press(Message::Navigate(p));
                col.push(btn)
            },
        );

        let sidebar = container(nav_buttons)
            .height(Length::Fill)
            .center_y(Length::Fill);

        // 顶部无字可拖动区 + 克制圆点关闭按钮
        let drag_area = mouse_area(
            Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(30.0)),
        )
        .on_press(Message::DragWindow);

        let close_btn = button(
            container(text("×").size(16).font(medium))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .padding(0)
        .style(theme::close_button_style)
        .on_press(Message::CloseWindow);

        let top_bar = row![drag_area, close_btn]
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let body: Element<'_, Message> = match self.page {
            Page::Home => self.view_home(),
            Page::Settings => self.view_settings(),
            Page::About => self.view_about(),
        };

        let main_card = container(column![top_bar, body].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([16, 22])
            .style(theme::main_card_style);

        container(
            row![sidebar, Space::new().width(14), main_card]
                .height(Length::Fill)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(6)
        .into()
    }

    fn view_home(&self) -> Element<'_, Message> {
        let bold = theme::font_with_weight(Weight::Bold);
        let semibold = theme::font_with_weight(Weight::Semibold);
        let medium = theme::font_with_weight(Weight::Medium);

        let game_ok = self
            .config
            .game_path
            .as_deref()
            .is_some_and(|s| game_finder::is_valid_game_dir(&PathBuf::from(s)));

        let has_update = match (&self.local_status, &self.latest_version) {
            (Some(st), Some(lat)) => installer::is_update_available(st, lat),
            _ => false,
        };

        let main_label = if self.busy {
            "处理中..."
        } else if !game_ok
            || self
                .local_status
                .as_ref()
                .and_then(|s| s.mod_version.as_ref())
                .is_none()
        {
            "安装汉化"
        } else if has_update {
            "更新汉化"
        } else {
            "检查更新"
        };

        let mut main_btn = button(
            container(text(main_label).size(16).font(semibold))
                .width(Length::Fill)
                .center_x(Length::Fill),
        )
        .width(Length::Fixed(210.0))
        .padding([14, 24])
        .style(theme::primary_button_style);

        if !self.busy {
            main_btn = main_btn.on_press(Message::StartAutoFlow(false));
        }

        let speed_display = if self.busy && !self.speed_text.is_empty() {
            text(&self.speed_text)
                .size(12)
                .font(medium)
                .color(theme::ACCENT)
        } else {
            text("").size(12)
        };

        let percent_text = if self.progress > 0.0 {
            format!("{:.0}%", self.progress * 100.0)
        } else {
            String::new()
        };

        let progress_block = column![
            row![
                text(&self.status)
                    .size(12)
                    .font(medium)
                    .color(theme::TEXT_SECONDARY),
                Space::new().width(Length::Fill),
                speed_display,
            ]
            .align_y(Alignment::Center),
            progress_bar(0.0..=1.0, self.progress)
                .girth(6)
                .style(theme::progress_bar_style),
            row![
                text(&self.bytes_text).size(11).color(theme::TEXT_SECONDARY),
                Space::new().width(Length::Fill),
                text(percent_text).size(11).color(theme::TEXT_SECONDARY),
            ],
        ]
        .spacing(8)
        .width(Length::Fixed(360.0));

        let mut hero = column![
            text("Limbus Company")
                .size(28)
                .font(bold)
                .color(theme::TEXT_PRIMARY),
            text("简体中文汉化")
                .size(15)
                .font(medium)
                .color(theme::TEXT_SECONDARY),
        ]
        .spacing(4)
        .align_x(Alignment::Center);

        if let Some(ref st) = self.local_status {
            if game_ok {
                let ver = st
                    .mod_version
                    .as_deref()
                    .map(|v| format!("v{v}"))
                    .unwrap_or_else(|| "未安装".to_string());
                let font = if st.using_backup_font {
                    "自定义字体"
                } else if st.font_installed {
                    "字体已就绪"
                } else {
                    "待补齐字体"
                };
                hero = hero.push(Space::new().height(4)).push(
                    container(text(format!("{ver}  ·  {font}")).size(11).font(medium))
                        .padding([4, 12])
                        .style(theme::pill_style(theme::ACCENT)),
                );
            }
        }

        container(
            column![
                hero,
                Space::new().height(22),
                main_btn,
                Space::new().height(24),
                progress_block,
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    }

    fn view_settings(&self) -> Element<'_, Message> {
        let semibold = theme::font_with_weight(Weight::Semibold);
        let medium = theme::font_with_weight(Weight::Medium);

        let ping_label = if self.pinging { "测速中..." } else { "测速" };
        let mut ping_btn = button(text(ping_label).size(12).font(medium))
            .padding([6, 16])
            .style(theme::secondary_button_style);
        if !self.pinging {
            ping_btn = ping_btn.on_press(Message::PingAllNodes);
        }

        let nodes_list = self.config.nodes.iter().fold(column![].spacing(10), |col, n| {
            let selected = n.id == self.config.active_node_id;
            let ping_text = match self.node_pings.get(&n.id) {
                Some(PingResult::Ok(ms)) => text(format!("{ms} ms"))
                    .size(12)
                    .font(medium)
                    .color(theme::SUCCESS),
                Some(PingResult::Err(e)) => text(e.clone())
                    .size(12)
                    .font(medium)
                    .color(theme::DANGER),
                None => text("").size(12),
            };

            let mut right = row![ping_text].spacing(10).align_y(Alignment::Center);
            if selected {
                right = right.push(
                    container(text("当前").size(11).font(medium))
                        .padding([4, 12])
                        .style(theme::pill_style(theme::ACCENT)),
                );
            } else {
                right = right.push(
                    button(text("切换").size(11).font(medium))
                        .padding([5, 14])
                        .style(theme::primary_button_style)
                        .on_press(Message::SelectNode(n.id.clone())),
                );
            }

            let card = container(
                row![
                    column![
                        text(&n.name)
                            .size(14)
                            .font(semibold)
                            .color(theme::TEXT_PRIMARY),
                        text(n.kind.label())
                            .size(11)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    right,
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([16, 18])
            .style(theme::node_card_style(selected));

            col.push(card)
        });

        column![
            row![
                text("节点")
                    .size(20)
                    .font(semibold)
                    .color(theme::TEXT_PRIMARY),
                Space::new().width(Length::Fill),
                ping_btn,
            ]
            .align_y(Alignment::Center),
            Space::new().height(12),
            scrollable(nodes_list).height(Length::Fill),
        ]
        .padding([6, 8])
        .height(Length::Fill)
        .into()
    }

    fn view_about(&self) -> Element<'_, Message> {
        let bold = theme::font_with_weight(Weight::Bold);
        let medium = theme::font_with_weight(Weight::Medium);

        let accent_bar = container(Space::new().width(28).height(3)).style(|_| container::Style {
            background: Some(iced::Background::Color(theme::ACCENT)),
            border: iced::Border {
                radius: iced::border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        });

        container(
            column![
                accent_bar,
                Space::new().height(12),
                text("Limbus Toolbox")
                    .size(26)
                    .font(bold)
                    .color(theme::TEXT_PRIMARY),
                text("Version 0.2.0")
                    .size(13)
                    .font(medium)
                    .color(theme::ACCENT),
                Space::new().height(18),
                text("简洁轻量的《边狱公司》跨平台汉化安装器。")
                    .size(13)
                    .color(theme::TEXT_PRIMARY),
                text("增量检查版本与字体状态，自动配置语言环境。")
                    .size(12)
                    .color(theme::TEXT_SECONDARY),
                Space::new().height(28),
                text("banchen123  ·  LocalizeLimbusCompany")
                    .size(11)
                    .color(theme::TEXT_SECONDARY),
            ]
            .spacing(5)
            .align_x(Alignment::Start),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([12, 36])
        .center_y(Length::Fill)
        .into()
    }
}
