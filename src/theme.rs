use iced::border::Radius;
use iced::font::{Family, Weight};
use iced::widget::{button, container, progress_bar};
use iced::{Background, Border, Color, Font, Shadow, Theme};

// 克制高级的暖橙 + 暖白配色体系
pub const ACCENT: Color = Color::from_rgb(0.918, 0.345, 0.047); // #EA580C 焦糖橙
pub const ACCENT_HOVER: Color = Color::from_rgb(0.761, 0.255, 0.047); // #C2410C 深燃橙
pub const ACCENT_DISABLED: Color = Color::from_rgb(0.84, 0.72, 0.65);

pub const CARD_BG: Color = Color::from_rgba(0.980, 0.973, 0.961, 0.80); // 轻微毛玻璃暖白
pub const SURFACE_SUBTLE: Color = Color::from_rgba(0.945, 0.925, 0.902, 0.72); // 浅暖灰
pub const SURFACE_HOVER: Color = Color::from_rgba(0.906, 0.878, 0.847, 0.86);
pub const TRACK_BG: Color = Color::from_rgba(0.922, 0.898, 0.871, 0.75);

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.110, 0.098, 0.090); // #1C1917 深墨
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.510, 0.467, 0.431); // #82776E 暖石
pub const SUCCESS: Color = Color::from_rgb(0.086, 0.506, 0.286); // #168149
pub const DANGER: Color = Color::from_rgb(0.863, 0.149, 0.149); // #DC2626

pub fn font_with_weight(weight: Weight) -> Font {
    #[cfg(target_os = "macos")]
    {
        Font {
            family: Family::Name("PingFang SC"),
            weight,
            ..Font::DEFAULT
        }
    }
    #[cfg(target_os = "windows")]
    {
        Font {
            family: Family::Name("Microsoft YaHei"),
            weight,
            ..Font::DEFAULT
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Font {
            weight,
            ..Font::DEFAULT
        }
    }
}

pub fn iced_theme() -> Theme {
    Theme::custom(
        "Banchen Refined".to_string(),
        iced::theme::Palette {
            background: Color::TRANSPARENT,
            text: TEXT_PRIMARY,
            primary: ACCENT,
            success: SUCCESS,
            warning: ACCENT,
            danger: DANGER,
        },
    )
}

/// 透明无边框底层（零残留背景色）
pub fn app_style(_theme: &Theme) -> iced::theme::Style {
    iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: TEXT_PRIMARY,
    }
}

/// 主窗口卡片：纯实色圆角、零描边、零透明阴影（避免 macOS WindowServer 黑边锯齿）
pub fn main_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(CARD_BG)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(20.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// 左侧独立悬浮按钮：锐利圆角、零描边、零外泄阴影
pub fn floating_nav_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        if active {
            let bg = match status {
                button::Status::Hovered | button::Status::Pressed => ACCENT_HOVER,
                _ => ACCENT,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: Color::WHITE,
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: Radius::from(14.0),
                },
                shadow: Shadow::default(),
                snap: true,
            }
        } else {
            let (bg, text_color) = match status {
                button::Status::Hovered | button::Status::Pressed => (SURFACE_HOVER, TEXT_PRIMARY),
                _ => (CARD_BG, TEXT_SECONDARY),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color,
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: Radius::from(14.0),
                },
                shadow: Shadow::default(),
                snap: true,
            }
        }
    }
}

/// 右上角克制关闭按钮
pub fn close_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, text_color) = match status {
        button::Status::Hovered | button::Status::Pressed => (DANGER, Color::WHITE),
        _ => (SURFACE_SUBTLE, TEXT_SECONDARY),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(999.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// 主操作按钮
pub fn primary_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => ACCENT_HOVER,
        button::Status::Disabled => ACCENT_DISABLED,
        button::Status::Active => ACCENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::WHITE,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(12.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// 次要按钮
pub fn secondary_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => SURFACE_HOVER,
        _ => SURFACE_SUBTLE,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(10.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// 节点卡片
pub fn node_card_style(selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if selected {
            Color::from_rgb(0.992, 0.941, 0.902) // #FDF0E6 极浅橙强调
        } else {
            SURFACE_SUBTLE
        })),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(14.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// 状态胶囊
pub fn pill_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color { a: 0.12, ..color })),
        text_color: Some(color),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(999.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// 极简纤细进度条
pub fn progress_bar_style(_theme: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: Background::Color(TRACK_BG),
        bar: Background::Color(ACCENT),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(999.0),
        },
    }
}
