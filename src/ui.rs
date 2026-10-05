// UI 层 —— 重新设计
//
// 设计语言：简洁高级感
//   · 中性暖调承载版面，全局只有一个橙色强调
//   · 用 1px 细描边划分区域，而不是大色块填充
//   · 侧边栏与内容区同色系，只用一条竖线分隔
//   · 统一间距节奏：所有区块间距都是 GAP
//   · 文字三级层次：主 / 次 / 弱
//
// 结构：
//   ┌──────────┬────────────────────────────────────┐
//   │ 开始      │                                    │
//   │ 设置      │  页面内容                  [ ✕ ]    │
//   │ 关于      │                                    │
//   └──────────┴────────────────────────────────────┘

use egui::{Align, Color32, CornerRadius, Layout, Rect, Sense, Stroke, Vec2};

use crate::app::{App, Page, Step};
use crate::theme::{self, Palette};

const SIDEBAR_W: f32 = 86.0;
const PAGE_PAD: f32 = 24.0;
const GAP: f32 = 16.0;

pub fn draw(ui: &mut egui::Ui, app: &mut App, p: &Palette) {
    install_style(ui.ctx(), app.dark, p);

    let full = ui.ctx().viewport_rect();
    ui.painter().rect_filled(full, 0, Color32::TRANSPARENT);

    // 整窗拖动：先注册（在下层），后注册的按钮仍会优先接收点击
    let drag = ui.interact(full, egui::Id::new("window_drag"), Sense::drag());
    if drag.drag_started() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    // **透明底**：这里刻意不铺任何不透明背景。
    // 窗口本身开了 with_transparent(true)，且 App::clear_color 返回全透明，
    // 因此面板之外（外层边距与中间的 12px 间隙）会直接透出桌面。
    // 只在左右两块独立的圆角面板上填色。

    // 左右分离：外面留边距，dock 与内容区之间留 12px 间隙
    const M: f32 = 12.0;
    const GAP_X: f32 = 12.0;
    let outer = full.shrink(M);

    // dock **上下缩小**：只包住三个选项，垂直居中悬浮。
    // 之前让它撑满整个高度，看起来像一条竖色带，不是"悬浮卡片"。
    const NAV_ITEM_H: f32 = 34.0;
    const NAV_ITEM_GAP: f32 = 6.0;
    const DOCK_PAD_Y: f32 = 14.0;
    let dock_h = NAV_ITEM_H * 3.0 + NAV_ITEM_GAP * 2.0 + DOCK_PAD_Y * 2.0;
    let dock_top = outer.min.y + (outer.height() - dock_h) / 2.0;

    let card = Rect::from_min_size(outer.min, Vec2::new(SIDEBAR_W, dock_h));
    let card = Rect::from_min_size(egui::pos2(card.min.x, dock_top), card.size());

    // 内容区仍是整高
    let content = Rect::from_min_max(
        egui::pos2(card.max.x + GAP_X, outer.min.y),
        outer.max,
    );

    // 内容面板：浅橙圆角
    ui.painter().add(egui::epaint::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(40),
    }.as_shape(content, CornerRadius::same(12)));
    ui.painter()
        .rect_filled(content, CornerRadius::same(12), p.bg_surface);

    sidebar_ui(ui, app, p, card);

    let page = Rect::from_min_max(
        egui::pos2(content.min.x + PAGE_PAD, content.min.y + 22.0),
        egui::pos2(content.max.x - PAGE_PAD, content.max.y - 14.0),
    );
    let mut page_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(page)
            .layout(Layout::top_down(Align::Min)),
    );

    match app.page {
        Page::Start => start_page(&mut page_ui, app, p),
        Page::Settings => settings_page(&mut page_ui, app, p),
        Page::About => about_page(&mut page_ui, app, p),
    }

    close_button(ui, p, content);
}

fn install_style(ctx: &egui::Context, dark: bool, p: &Palette) {
    ctx.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });

    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.bg_surface;
    v.window_stroke = Stroke::NONE;
    v.override_text_color = Some(p.text_primary);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.hovered.weak_bg_fill = p.bg_hover;
    v.selection.bg_fill = p.accent;
    ctx.set_visuals(v);

    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
    });
}

// ==================== 侧边栏 ====================

fn sidebar_ui(ui: &mut egui::Ui, app: &mut App, p: &Palette, card: Rect) {
    let radius = CornerRadius::same(12);

    // 悬浮卡片
    ui.painter().add(
        egui::epaint::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(52),
        }
        .as_shape(card, radius),
    );
    ui.painter().rect_filled(card, radius, p.bg_sidebar);

    // 三个按钮用**绝对定位**逐个摆放。
    //
    // 之前用循环 + add_space：循环在最后一个按钮后面也补了一次间距，
    // 而卡片高度是按"只有按钮之间有间距"算的，于是最后一个按钮被顶到
    // 偏下的位置，看起来"要掉下来"。绝对定位可以精确控制，不会出现这种偏差。
    let item_h: f32 = 34.0;
    let item_gap: f32 = 6.0;
    let pad_x: f32 = 10.0;

    let items_total = item_h * 3.0 + item_gap * 2.0;
    let start_y = card.min.y + (card.height() - items_total) / 2.0;
    let item_x = card.min.x + pad_x;
    let item_w = card.width() - pad_x * 2.0;

    for (i, page) in Page::ALL.iter().enumerate() {
        let top = start_y + i as f32 * (item_h + item_gap);
        let r = Rect::from_min_size(egui::pos2(item_x, top), Vec2::new(item_w, item_h));

        let selected = app.page == *page;
        let resp = ui.interact(r, egui::Id::new(("nav", page.label())), Sense::click());

        // 三个选项都要像**按钮**，而不是浮在左边的字。
        // 选中：深橙实心；未选中：浅色底 + 描边，悬停时加深。
        if selected {
            ui.painter().rect_filled(r, CornerRadius::same(8), p.accent);
        } else {
            let (fill, border) = if resp.hovered() {
                (p.bg_hover, p.on_orange)
            } else {
                // 常态也给一层浅底 + 描边，明确"这是个按钮"
                (Color32::from_white_alpha(40), p.on_orange.gamma_multiply(0.55))
            };
            ui.painter().rect(
                r,
                CornerRadius::same(8),
                fill,
                Stroke::new(1.0, border),
                egui::epaint::StrokeKind::Inside,
            );
        }

        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            page.label(),
            egui::FontId::proportional(13.0),
            if selected { p.on_accent } else { p.on_orange },
        );

        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.page = *page;
        }
    }
}

// ==================== 关闭按钮 ====================

fn close_button(ui: &mut egui::Ui, p: &Palette, content: Rect) {
    let size = 24.0;
    let rect = Rect::from_min_size(
        egui::pos2(content.max.x - size - 14.0, content.min.y + 14.0),
        Vec2::splat(size),
    );

    let resp = ui.interact(rect, egui::Id::new("close"), Sense::click());

    // 常态透明，悬停才出现底色
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), p.bg_hover);
    }

    // 用线段画叉，不依赖字体（避免缺字形显示成方框）
    let inset = 8.0;
    let a = rect.min + Vec2::splat(inset);
    let b = rect.max - Vec2::splat(inset);
    let stroke = Stroke::new(1.4, p.text_secondary);
    ui.painter().line_segment([a, egui::pos2(b.x, b.y)], stroke);
    ui.painter()
        .line_segment([egui::pos2(a.x, b.y), egui::pos2(b.x, a.y)], stroke);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

// ==================== 开始页 ====================

/// 清晰的自上而下层次：标题 → 版本 → 主操作 → 进度 → 次要操作 → 路径。
/// 区块间距统一 GAP，整体高度恒定（进度条常驻）。
fn start_page(ui: &mut egui::Ui, app: &mut App, p: &Palette) {
    let area = ui.available_rect_before_wrap();
    let x = area.min.x;
    let w = area.width();

    let busy = app.progress.step().is_busy();
    let vinfo = app.version_info();
    let checking = app
        .version_checking
        .load(std::sync::atomic::Ordering::Relaxed);
    let downloading = app.progress.step() == Step::Downloading;

    let mut y = area.min.y;

    // ---- 标题 ----
    text_at(ui, x, y, "banchen123の汉化工具", 22.0, p.text_primary);
    y += 32.0;

    // ---- 版本行：状态圆点 + 文案，整行可点 ----
    let (dot_color, label) = if checking {
        (p.text_muted, "正在检查版本".to_string())
    } else {
        match vinfo.status() {
            crate::version::Status::UpdateAvailable => (p.accent, vinfo.summary()),
            crate::version::Status::UpToDate => {
                (Color32::from_rgb(0x2E, 0x7D, 0x32), vinfo.summary())
            }
            _ => (p.text_muted, vinfo.summary()),
        }
    };
    ui.painter().circle_filled(egui::pos2(x + 4.0, y + 8.0), 3.5, dot_color);
    text_at(ui, x + 14.0, y, &label, 12.0, p.text_secondary);

    let ver_rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, 18.0));
    if ui
        .interact(ver_rect, egui::Id::new("ver"), Sense::click())
        .clicked()
    {
        app.check_version();
    }
    y += 18.0 + GAP + 8.0;

    // ---- 主操作：占满整宽，深橙底白字 ----
    // 处在任何忙碌阶段都能取消。
    // 之前只在 Downloading 阶段把按钮变成"取消下载"，解压/装字体时
    // 按钮仍是"更新汉化"，点了既不取消也不重装 —— 完全没有反应。
    let main_label = if busy {
        "取消"
    } else {
        match vinfo.status() {
            crate::version::Status::UpdateAvailable => "更新汉化",
            crate::version::Status::NotInstalled => "安装汉化",
            _ => "一键安装汉化",
        }
    };
    let btn = Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, 46.0));
    let bresp = ui.interact(btn, egui::Id::new("main"), Sense::click());
    let fill = if bresp.hovered() {
        p.accent_hover
    } else {
        p.accent
    };
    ui.painter().rect_filled(btn, CornerRadius::same(9), fill);
    ui.painter().text(
        btn.center(),
        egui::Align2::CENTER_CENTER,
        main_label,
        egui::FontId::proportional(16.0),
        p.on_accent,
    );
    if bresp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if bresp.clicked() {
        if busy {
            app.cancel();
        } else {
            app.start_install(app.full_scan);
        }
    }
    y += 46.0 + 10.0;

    // ---- 进度条：常驻，高度恒定 ----
    progress_bar(
        ui,
        Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, 8.0)),
        app,
        p,
    );
    y += 8.0 + 10.0;

    // ---- 进度数值行：左百分比，右速度或状态 ----
    let frac = app.progress.fraction().unwrap_or(0.0);
    text_at(ui, x, y, &format!("{:.0}%", frac * 100.0), 11.0, p.text_muted);

    let right_txt = if downloading {
        crate::app::fmt_speed(app.progress.speed())
    } else {
        app.status.clone()
    };
    if !right_txt.is_empty() {
        let g = ui.painter().layout_no_wrap(
            right_txt,
            egui::FontId::proportional(11.0),
            p.text_muted,
        );
        let gw = g.size().x;
        ui.painter().galley(egui::pos2(x + w - gw, y), g, p.text_muted);
    }
    y += 18.0 + GAP;

    // ---- 分隔线 ----
    ui.painter().line_segment(
        [egui::pos2(x, y), egui::pos2(x + w, y)],
        Stroke::new(1.0, p.border),
    );
    y += GAP - 4.0;

    // ---- 次要操作：文字按钮（弱化，不与主按钮争重心）----
    let mut bx = x;
    if text_button(ui, &mut bx, y, "强力寻找", p) {
        app.start_install(true);
    }
    if text_button(ui, &mut bx, y, "手动选择路径", p) {
        app.show_manual = !app.show_manual;
    }
    y += 30.0;

    // ---- 游戏目录 ----
    if let Some(path) = &app.game_path {
        y += 4.0;
        text_at(ui, x, y, "游戏目录", 10.0, p.text_muted);
        y += 14.0;
        let g = ui.painter().layout(
            path.display().to_string(),
            egui::FontId::proportional(11.0),
            p.text_secondary,
            w,
        );
        ui.painter().galley(egui::pos2(x, y), g, p.text_secondary);
    }

    // ---- 手动选择路径：直接弹系统文件管理器 ----
    // 原来是让用户手填路径，这不合理 —— 正常的目录选择应该是原生对话框。
    // 这里改成点击后立刻弹出访达 / 资源管理器。
    if app.show_manual {
        let my = area.max.y - 34.0;
        let bw = 150.0;
        let brect = Rect::from_min_size(egui::pos2(x, my), Vec2::new(bw, 30.0));
        let bresp = ui.interact(brect, egui::Id::new("pick_dir"), Sense::click());

        let fill = if bresp.hovered() { p.accent_hover } else { p.accent };
        ui.painter().rect_filled(brect, CornerRadius::same(8), fill);
        ui.painter().text(
            brect.center(),
            egui::Align2::CENTER_CENTER,
            "选择游戏目录…",
            egui::FontId::proportional(12.5),
            p.on_accent,
        );
        if bresp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if bresp.clicked() {
            if let Some(dir) = app.pick_folder() {
                if crate::locate::is_game_dir(&dir) {
                    app.game_path = Some(dir);
                    app.status = "已设置游戏目录".to_string();
                    app.check_version();
                } else {
                    app.status = "该目录下没有找到 LimbusCompany.exe".to_string();
                }
            }
        }
    }
}

/// 细进度条（5px 高），数值单独一行显示
fn progress_bar(ui: &mut egui::Ui, rect: Rect, app: &App, p: &Palette) {
    let r = CornerRadius::same(4);
    ui.painter().rect_filled(rect, r, p.border);
    let frac = app.progress.fraction().unwrap_or(0.0);
    if frac > 0.0 {
        let f = Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
        ui.painter().rect_filled(f, r, p.accent);
    }
}

// ==================== 设置页 ====================

fn settings_page(ui: &mut egui::Ui, app: &mut App, p: &Palette) {
    let area = ui.available_rect_before_wrap();
    let x = area.min.x;
    let w = area.width();
    let mut y = area.min.y;

    text_at(ui, x, y, "设置", 22.0, p.text_primary);
    y += 32.0;

    // ---- 四个选项 ----
    toggle_row(ui, x, &mut y, w, &mut app.dark, "深色模式", p);
    toggle_row(ui, x, &mut y, w, &mut app.full_scan, "强力寻找", p);
    let mac = if cfg!(target_os = "windows") {
        "macOS 模式（一般无需开启）"
    } else {
        "macOS 模式"
    };
    toggle_row(ui, x, &mut y, w, &mut app.macos_mode, mac, p);
    // 直接卸载，不弹确认框（用户要求：点一下就是卸载）
    if action_row(ui, x, &mut y, w, "卸载汉化", app.game_path.is_some(), p) {
        app.uninstall();
    }

    // ---- 游戏目录：放到选项之后 ----
    y += 6.0;
    ui.painter().line_segment(
        [egui::pos2(x, y), egui::pos2(x + w, y)],
        Stroke::new(1.0, p.border),
    );
    y += GAP - 4.0;

    text_at(ui, x, y, "游戏目录", 10.0, p.text_muted);
    y += 14.0;
    let path_text = app
        .game_path
        .as_ref()
        .map(|q| q.display().to_string())
        .unwrap_or_else(|| "尚未定位".to_string());
    let g = ui.painter().layout(
        path_text,
        egui::FontId::proportional(11.0),
        p.text_secondary,
        w,
    );
    ui.painter().galley(egui::pos2(x, y), g, p.text_secondary);

}

fn toggle_row(
    ui: &mut egui::Ui,
    x: f32,
    y: &mut f32,
    w: f32,
    value: &mut bool,
    label: &str,
    p: &Palette,
) {
    row_core(ui, x, *y, label, Some(*value), true, p);
    let rect = Rect::from_min_size(egui::pos2(x, *y), Vec2::new(w, 24.0));
    let resp = ui.interact(rect, egui::Id::new(("toggle", label)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *value = !*value;
    }
    *y += 24.0 + 6.0;
}

fn action_row(
    ui: &mut egui::Ui,
    x: f32,
    y: &mut f32,
    w: f32,
    label: &str,
    enabled: bool,
    p: &Palette,
) -> bool {
    row_core(ui, x, *y, label, None, enabled, p);
    let rect = Rect::from_min_size(egui::pos2(x, *y), Vec2::new(w, 24.0));
    let resp = ui.interact(
        rect,
        egui::Id::new(("action", label)),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    *y += 24.0 + 6.0;
    enabled && resp.clicked()
}

/// 选项行的统一绘制：方框 + 文字
fn row_core(
    ui: &mut egui::Ui,
    x: f32,
    y: f32,
    label: &str,
    checked: Option<bool>,
    enabled: bool,
    p: &Palette,
) {
    let box_side = 15.0;
    let cy = y + 12.0;
    let b = Rect::from_min_size(egui::pos2(x, cy - box_side / 2.0), Vec2::splat(box_side));

    let border = if enabled {
        p.border
    } else {
        p.border.gamma_multiply(0.6)
    };
    let text = if enabled { p.text_primary } else { p.text_muted };

    ui.painter().rect(
        b,
        CornerRadius::same(4),
        p.bg_surface,
        Stroke::new(1.2, border),
        egui::epaint::StrokeKind::Inside,
    );

    if let Some(true) = checked {
        let c = b.center();
        let st = Stroke::new(1.6, p.accent);
        ui.painter().line_segment(
            [egui::pos2(c.x - 4.0, c.y), egui::pos2(c.x - 1.0, c.y + 3.0)],
            st,
        );
        ui.painter().line_segment(
            [
                egui::pos2(c.x - 1.0, c.y + 3.0),
                egui::pos2(c.x + 4.5, c.y - 4.0),
            ],
            st,
        );
    }

    ui.painter().text(
        egui::pos2(b.max.x + 9.0, cy),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.5),
        text,
    );
}

// ==================== 关于页 ====================

fn about_page(ui: &mut egui::Ui, _app: &mut App, p: &Palette) {
    let area = ui.available_rect_before_wrap();
    let x = area.min.x;
    let mut y = area.min.y;

    text_at(ui, x, y, "关于", 22.0, p.text_primary);
    y += 36.0;

    let lines: [(&str, f32, Color32); 4] = [
        ("banchen123 の汉化工具", 14.0, p.text_primary),
        ("版本 1.0.0 · Rust / egui 重写版", 11.5, p.text_secondary),
        ("汉化资源来自 LocalizeLimbusCompany 项目", 11.5, p.text_muted),
        ("本工具仅安装语言包，不分发游戏本体", 11.5, p.text_muted),
    ];
    for (t, size, color) in lines {
        let g = ui
            .painter()
            .layout_no_wrap(t.to_string(), egui::FontId::proportional(size), color);
        let h = g.size().y;
        ui.painter().galley(egui::pos2(x, y), g, color);
        y += h + 9.0;
    }

    y += 14.0;
    let mut bx = x;
    if text_button(ui, &mut bx, y, "打开项目主页", p) {
        let _ = open_url("https://github.com/LocalizeLimbusCompany/LocalizeLimbusCompany");
    }
}

// ==================== 自绘控件 ====================

fn text_at(ui: &mut egui::Ui, x: f32, y: f32, t: &str, size: f32, color: Color32) {
    let g = ui
        .painter()
        .layout_no_wrap(t.to_string(), egui::FontId::proportional(size), color);
    ui.painter().galley(egui::pos2(x, y), g, color);
}

/// 次级按钮：**保留按钮形态**（浅底 + 描边）。
///
/// 之前做成纯文字，看起来像标签而不是可点的控件 ——
/// 失去可点击的视觉暗示是可用性问题，不只是好不好看。
/// 前进 `bx` 到下一个按钮起点。
fn text_button(ui: &mut egui::Ui, bx: &mut f32, y: f32, label: &str, p: &Palette) -> bool {
    let g = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.0),
        p.text_secondary,
    );
    let pad = 14.0;
    let rect = Rect::from_min_size(
        egui::pos2(*bx, y),
        Vec2::new(g.size().x + pad * 2.0, 30.0),
    );

    let resp = ui.interact(rect, egui::Id::new(("tbtn", label)), Sense::click());

    let (fill, border, color) = if resp.hovered() {
        (p.accent_soft, p.accent, p.accent)
    } else {
        (p.bg_surface, p.border, p.text_secondary)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, border),
        egui::epaint::StrokeKind::Inside,
    );

    let g2 = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.0),
        color,
    );
    ui.painter().galley(
        egui::pos2(rect.center().x - g2.size().x / 2.0, rect.center().y - g2.size().y / 2.0),
        g2,
        color,
    );

    *bx = rect.max.x + 8.0;

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let cmd = "xdg-open";

    std::process::Command::new(cmd).arg(url).spawn().map(|_| ())
}

/// 供版本模块引用的展示用常量（保持 theme 的真正出处）
#[allow(dead_code)]
fn _assert_theme_link() {
    let _ = theme::PRIMARY_ORANGE;
}
