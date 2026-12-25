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
        panic!("嵌入 Windows 图标失败: {e}");
    }
}
