// 主题：配色与字体
//
// 配色说明：
// 原版是「浅米色内容区 + 橙色点缀」。按用户要求改为**整窗橙色色调**，
// 采用两层橙构成层次感：
//   侧边栏 = 深橙（饱和），内容区 = 浅橙（柔和、保证文字可读性）
// 这样整窗都是橙色系，同时内容区仍是深色字，对比度足够。

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily};

// ======================================================================
// 配色
// ======================================================================
//
// 结构：**左侧悬浮圆角 dock + 右侧内容区**，左右分离。
//
// 亮橙底上不能用白字（#FF8C2B 配白字仅 2.3:1），所以 dock 上的文字一律深棕。

// ---- 浅色 ----
/// 窗口最底层（dock 与内容区之间的缝隙透出）
pub const LIGHT_BG_APP: Color32 = Color32::from_rgb(0xF6, 0xEC, 0xE0);
/// 内容区：浅橙
pub const LIGHT_BG_SURFACE: Color32 = Color32::from_rgb(0xFF, 0xE3, 0xC6);
/// 左侧 dock：亮橙悬浮卡片
pub const LIGHT_BG_SIDEBAR: Color32 = Color32::from_rgb(0xFF, 0xA8, 0x57);
/// dock 未选中项悬停底：比卡片浅一档
pub const LIGHT_BG_HOVER: Color32 = Color32::from_rgb(0xFF, 0xC4, 0x8A);
/// 内容区描边
pub const LIGHT_BORDER: Color32 = Color32::from_rgb(0xE8, 0xBE, 0x94);
/// 内容区文字三级
pub const LIGHT_TEXT_PRIMARY: Color32 = Color32::from_rgb(0x3D, 0x1E, 0x06);
pub const LIGHT_TEXT_SECONDARY: Color32 = Color32::from_rgb(0x8C, 0x4A, 0x14);
pub const LIGHT_TEXT_MUTED: Color32 = Color32::from_rgb(0x7A, 0x42, 0x12);
/// dock 上的文字（亮橙底 → 深棕）
pub const LIGHT_TEXT_ON_ORANGE: Color32 = Color32::from_rgb(0x3D, 0x1E, 0x06);

// ---- 深色 ----
pub const DARK_BG_APP: Color32 = Color32::from_rgb(0x1F, 0x14, 0x0C);
pub const DARK_BG_SURFACE: Color32 = Color32::from_rgb(0x2E, 0x1E, 0x12);
pub const DARK_BG_SIDEBAR: Color32 = Color32::from_rgb(0x8A, 0x45, 0x0A);
pub const DARK_BG_HOVER: Color32 = Color32::from_rgb(0xA8, 0x55, 0x0E);
pub const DARK_BORDER: Color32 = Color32::from_rgb(0x4A, 0x33, 0x1E);
pub const DARK_TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF7, 0xEC, 0xDE);
pub const DARK_TEXT_SECONDARY: Color32 = Color32::from_rgb(0xD8, 0xB0, 0x88);
pub const DARK_TEXT_MUTED: Color32 = Color32::from_rgb(0xC0, 0x96, 0x6C);
pub const DARK_TEXT_ON_ORANGE: Color32 = Color32::from_rgb(0xFF, 0xF0, 0xDC);

// ---- 强调色 ----
pub const PRIMARY_ORANGE: Color32 = Color32::from_rgb(0xC9, 0x4C, 0x12);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(0xAA, 0x3B, 0x0A);
pub const PRIMARY_SOFT: Color32 = Color32::from_rgb(0xFF, 0xEF, 0xE0);
pub const ON_ORANGE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

pub const LIGHT_BG_CONTENT: Color32 = LIGHT_BG_SURFACE;
pub const LIGHT_SIDEBAR: Color32 = LIGHT_BG_SIDEBAR;
pub const LIGHT_HOVER_SIDEBAR: Color32 = LIGHT_BG_HOVER;
pub const DARK_BG_CONTENT: Color32 = DARK_BG_SURFACE;
pub const DARK_SIDEBAR: Color32 = DARK_BG_SIDEBAR;
pub const DARK_HOVER_SIDEBAR: Color32 = DARK_BG_HOVER;

// ======================================================================
// 布局常量：全部取自原 C# 版 MainWindow.cs 的真实数值，请勿随意改动
// ======================================================================

/// 主网格外边距（原版 `new Thickness(16)`）
pub const WINDOW_MARGIN: f32 = 12.0;
/// 侧边栏宽度（原版列定义 "120, 16, *" 的第一列）
pub const SIDEBAR_W: f32 = 92.0; // 用户反馈「三个按钮这么大的矩形有点空」，从 120 收到 92
/// 侧边栏与内容区之间的间隔（同上第二列）
pub const COLUMN_GAP: f32 = 16.0;
/// 内容区圆角（原版 `new CornerRadius(10)`）
pub const CONTENT_RADIUS: u8 = 10;

/// 导航按钮高度（原版 `Height = 40`）
pub const NAV_H: f32 = 30.0; // 从 40 收到 30，按钮不再显得空旷
/// 导航按钮上下外边距（原版 `Margin = new Thickness(0, 3, 0, 3)`）
pub const NAV_VMARGIN: f32 = 2.0; // 三个选项之间更紧凑
/// 导航按钮字号（原版 `FontSize = 16`）
pub const NAV_FONTSIZE: f32 = 13.0; // 字号随按钮一起收小
/// 导航按钮圆角（原版 `new CornerRadius(8)`）
pub const NAV_RADIUS: u8 = 6; // 按钮变小，圆角同步收小

/// 主操作按钮尺寸（原版 220 x 44）
pub const MAIN_BTN_W: f32 = 220.0;
pub const MAIN_BTN_H: f32 = 44.0;
/// 主操作按钮字号（原版 `FontSize = 17`）
pub const MAIN_FONTSIZE: f32 = 17.0;
/// 主操作按钮圆角（原版 `new CornerRadius(8)`）
pub const MAIN_RADIUS: u8 = 8;

/// 次级按钮尺寸（原版 100 x 28）
pub const SUB_BTN_W: f32 = 100.0;
pub const SUB_BTN_H: f32 = 28.0;
/// 次级按钮字号（原版 `FontSize = 12`）
pub const SUB_FONTSIZE: f32 = 12.0;
/// 次级按钮圆角（原版 `new CornerRadius(6)`）
pub const SUB_RADIUS: u8 = 6;
/// 次级按钮横向间距（原版 `Spacing = 10`）
pub const SUB_BTN_GAP: f32 = 10.0;

/// 页面标题字号（原版 `FontSize = 15`）
pub const TITLE_FONTSIZE: f32 = 15.0;
/// 状态文字字号（原版 `FontSize = 12`）
pub const STATUS_FONTSIZE: f32 = 12.0;
/// 状态文字最大宽度（原版 `MaxWidth = 250`）
pub const STATUS_MAX_W: f32 = 250.0;
/// 开始页纵向间距（原版 `Spacing = 14`）
pub const START_SPACING: f32 = 14.0;

/// 关闭按钮尺寸与位置（原版 26x26，距右上 10,10）
pub const CLOSE_SIZE: f32 = 26.0;
pub const CLOSE_MARGIN: f32 = 10.0;
/// 关闭按钮字号（原版 `FontSize = 13`）
pub const CLOSE_FONTSIZE: f32 = 13.0;
/// 关闭按钮圆角（原版 `new CornerRadius(6)`）
pub const CLOSE_RADIUS: u8 = 6;

/// 当前主题下的一整套颜色
#[derive(Clone, Copy)]
pub struct Palette {
    /// 应用最底层背景
    pub bg_app: Color32,
    /// 卡片/面板背景
    pub bg_surface: Color32,
    /// 侧边栏背景
    pub bg_sidebar: Color32,
    /// 悬停底色
    pub bg_hover: Color32,
    /// 分隔线 / 描边
    pub border: Color32,
    /// 文字三级
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    /// 全局唯一的强调色
    pub accent: Color32,
    pub accent_hover: Color32,
    /// 强调色的浅色版（用于淡背景）
    pub accent_soft: Color32,
    /// 压在强调色上的文字
    pub on_accent: Color32,
    /// 压在亮橙 dock 上的文字（深棕，不是白色）
    pub on_orange: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            bg_app: LIGHT_BG_APP,
            bg_surface: LIGHT_BG_SURFACE,
            bg_sidebar: LIGHT_BG_SIDEBAR,
            bg_hover: LIGHT_BG_HOVER,
            border: LIGHT_BORDER,
            text_primary: LIGHT_TEXT_PRIMARY,
            text_secondary: LIGHT_TEXT_SECONDARY,
            text_muted: LIGHT_TEXT_MUTED,
            accent: PRIMARY_ORANGE,
            accent_hover: PRIMARY_HOVER,
            accent_soft: PRIMARY_SOFT,
            on_accent: ON_ORANGE,
            on_orange: LIGHT_TEXT_ON_ORANGE,
        }
    }

    pub fn dark() -> Self {
        Self {
            bg_app: DARK_BG_APP,
            bg_surface: DARK_BG_SURFACE,
            bg_sidebar: DARK_BG_SIDEBAR,
            bg_hover: DARK_BG_HOVER,
            border: DARK_BORDER,
            text_primary: DARK_TEXT_PRIMARY,
            text_secondary: DARK_TEXT_SECONDARY,
            text_muted: DARK_TEXT_MUTED,
            accent: PRIMARY_ORANGE,
            accent_hover: PRIMARY_HOVER,
            accent_soft: PRIMARY_SOFT,
            on_accent: ON_ORANGE,
            on_orange: DARK_TEXT_ON_ORANGE,
        }
    }

    pub fn of(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }
}

/// 加载系统中文字体。
///
/// 注意：原 C# 版把 9.18MB 的 Sarasa Gothic 字体包内嵌进程序；本版改为
/// 运行时从系统字体目录加载，一是能显著缩小交付体积，二是 egui 只需
/// 一个能显示中文的字体即可，游戏内的字体安装逻辑不受影响。
pub fn install_fonts(ctx: &Context) {
    let Some((_path, bytes)) = load_system_cjk_font() else {
        // 没找到中文字体时不阻塞启动，此时中文会显示为方框
        return;
    };

    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "cjk".to_owned(),
        std::sync::Arc::new(FontData::from_owned(bytes)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        // 放在默认拉丁字体之后，保证中英混排自然
        .push("cjk".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("cjk".to_owned());

    ctx.set_fonts(fonts);
}

/// 查找并读取系统中文字体，返回 (路径, 字节数)。供自检使用。
pub fn find_system_cjk_font() -> Option<(String, usize)> {
    for path in system_cjk_font_candidates() {
        if let Ok(meta) = std::fs::metadata(path) {
            if meta.is_file() {
                return Some((path.to_string(), meta.len() as usize));
            }
        }
    }
    None
}

/// 实际读取字体字节
fn load_system_cjk_font() -> Option<(String, Vec<u8>)> {
    for path in system_cjk_font_candidates() {
        if let Ok(bytes) = std::fs::read(path) {
            return Some((path.to_string(), bytes));
        }
    }
    None
}

/// 各平台常见中文字体路径，按优先级排列。
///
/// 关于 TTC：epaint 0.35 使用 `skrifa::FontRef::from_index` 解析字体，
/// 原生支持字体集合文件，会自动取用第 0 个字面（FontData.index 默认为 0）。
/// 因此这里可以放心使用 PingFang.ttc / msyh.ttc 这类集合字体。
fn system_cjk_font_candidates() -> Vec<&'static str> {
    if cfg!(target_os = "windows") {
        vec![
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\msyh.ttf",
            r"C:\Windows\Fonts\simhei.ttf",
            r"C:\Windows\Fonts\simsun.ttc",
            r"C:\Windows\Fonts\Deng.ttf",
        ]
    } else if cfg!(target_os = "macos") {
        vec![
            // PingFang 在部分系统版本上位于 Supplemental
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/Supplemental/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/Supplemental/Songti.ttc",
            // 最后兜底：单文件、CJK 覆盖完整的 Arial Unicode
            "/Library/Fonts/Arial Unicode.ttf",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        ]
    } else {
        vec![
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
    }
}
