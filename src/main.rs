#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod downloader;
mod game_finder;
mod installer;
mod nodes;
mod theme;

use iced::{window, Font, Size};

fn main() -> iced::Result {
    iced::application(app::App::boot, app::App::update, app::App::view)
        .title("banchen123 · Limbus Toolbox")
        .theme(app::App::theme)
        .style(app::App::style)
        .subscription(app::App::subscription)
        .window(window::Settings {
            size: Size::new(720.0, 420.0),
            resizable: false,
            decorations: false,
            transparent: true,
            blur: true,
            ..Default::default()
        })
        .default_font(default_cjk_font())
        .run()
}

fn default_cjk_font() -> Font {
    #[cfg(target_os = "macos")]
    {
        Font::with_name("PingFang SC")
    }
    #[cfg(target_os = "windows")]
    {
        Font::with_name("Microsoft YaHei")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Font::DEFAULT
    }
}
