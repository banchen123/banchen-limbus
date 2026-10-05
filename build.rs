// 构建脚本：在 **Windows 目标** 下把图标与版本信息嵌入可执行文件。
//
// 注意：不能用 #[cfg(target_os = "windows")] 判断 ——
// build.rs 是在宿主机上编译运行的（交叉编译时宿主是 macOS），
// 那个 cfg 恒为 false，嵌入逻辑永远不会执行。
// 必须读 cargo 提供的环境变量 CARGO_CFG_TARGET_OS 来判断目标平台。
fn main() {
    println!("cargo:rerun-if-changed=assets/banchen123.ico");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/banchen123.ico");
    res.set("ProductName", "banchen123 汉化工具");
    res.set("FileDescription", "Limbus Company 汉化安装工具");
    res.set("LegalCopyright", "banchen123");
    if let Err(e) = res.compile() {
        // 不要静默失败：图标嵌不进去应当让构建者知道
        panic!("嵌入 Windows 图标失败: {e}");
    }
    println!("cargo:warning=已嵌入 Windows 图标与版本信息");
}
