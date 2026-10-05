// 平台相关：Wine/CrossOver 检测、环境变量设置、降级渲染
// 对齐原 C# 版 Program.cs 与 MainWindow.cs 中的 Wine 处理逻辑

/// 启动时按平台设置环境。
pub fn init_environment() {
    if is_wine() {
        // Wine / CrossOver 下 GPU 路径容易黑屏，强制软件渲染
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
        std::env::set_var("WGPU_BACKEND", "gl");
        std::env::set_var("WINEDLLOVERRIDES", "winemenubuilder.exe=d");
    }

    // macOS 上 CrossOver 常见，禁用 Metal 可以规避花屏
    if cfg!(target_os = "macos") && is_wine() {
        std::env::set_var("METAL_DEVICE_WRAPPER_TYPE", "0");
    }
}

/// 是否运行在 Wine / CrossOver 环境中。
/// 原版检测的是 WINELOADERNOEXEC / WINE / WINEPREFIX 三个变量。
pub fn is_wine() -> bool {
    for key in ["WINELOADERNOEXEC", "WINE", "WINEPREFIX"] {
        if let Ok(v) = std::env::var(key) {
            if !v.is_empty() {
                return true;
            }
        }
    }
    false
}

