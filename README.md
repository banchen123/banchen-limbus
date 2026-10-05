# banchen123 の 汉化工具

Limbus Company 简中汉化安装工具，Rust + egui 重写版。

- macOS / Windows 双平台，单文件交付
- 无需任何运行时依赖（7z 解压器、字体包、证书链全部内置）
- macOS 约 16 MB，Windows 约 15.6 MB

## 下载

编译好的产物在 [`dist/`](dist/) 目录：

| 平台 | 文件 |
|---|---|
| macOS | `dist/banchen123-v1.0.0.app` |
| Windows | `dist/banchen123-windows-x64-v1.0.0.exe` |

> macOS 未做 Apple 签名，首次打开若提示"无法验证开发者"，
> 请右键点 app → 打开，或到「系统设置 → 隐私与安全性」点「仍要打开」。

## 功能

- 自动定位 Steam / CrossOver 中的游戏目录，找不到可用原生文件对话框手动选择
- 自动比对汉化版本，已是最新则跳过下载
- 10 线程分块下载，显示百分比与实时速度
- 内置官方 7z 解压，解压前后均做完整性校验
- 安装后自动把游戏语言配置指向 `LLC_zh-CN`
- 一键卸载（删除 `Lang/LLC_zh-CN`，不影响游戏本体）

## 命令行参数

```
--selftest              自检（字体包 / 游戏定位 / 网络 / 版本检测）
--install [游戏目录]     无界面安装
--local <汉化包.7z>      使用本地汉化包跳过下载（离线或慢网）
```

把可执行文件改名为 `Banchen123`（Windows 为 `Banchen123.exe`）后运行，
会进入**精简模式**：跳过界面直接自动查找并安装。

## 从源码构建

需要 Rust 1.92+。macOS 上交叉编译 Windows 版还需 `mingw-w64`（`brew install mingw-w64`）。

```bash
./package.sh all    # 构建两个平台
./package.sh mac    # 只构建 macOS
./package.sh win    # 只构建 Windows
cargo test --release
```

`package.sh` 内置产物校验：macOS 版出现非系统库依赖、或 Windows 版
缺少图标资源 / 依赖 mingw 运行时，都会直接报错而不是产出坏包。

### 两个平台对环境的要求不同

- **macOS 构建**：`PATH` 里不能有 `/opt/homebrew/bin`，
  否则会动态链接到 Homebrew 的 `liblzma`，发给别人后直接打不开。
  本仓库通过 `xz2` 的 `static` feature 静态链接解决。
- **Windows 构建**：`PATH` 里必须有 `/opt/homebrew/bin`，否则找不到
  `x86_64-w64-mingw32-gcc`。

## 实现要点

### 为什么内嵌官方 7z 而不是用 Rust 解压库

Rust 的 7z 库解上游汉化包时会**静默漏掉末尾若干文件**（实测 2342 个里少 6 个），
而且返回成功。因此本工具内嵌官方 7z 二进制（macOS / Windows 各一份，xz 压缩存放），
解压时释放到临时目录调用；失败才回退到 Rust 库，并且会核对解出的文件数。

Wine 场景尤其需要内置：很多 Wine 发行版不自带 7z。

### 为什么调用子进程不会死锁

原 C# 版用 `RedirectStandardError` + `WaitForExit` 后再读 stderr，
管道写满时会死锁。本版改用 `Command::output()`，由标准库负责排空管道。

### 版本检测

对齐 LLC_MOD_Toolbox 的做法：

```
最新版本 = GitHub release 的 tag_name
本地版本 = LimbusCompany_Data/Lang/LLC_zh-CN/Info/version.json 的 version 字段
  version.json 不存在 → 未安装
  本地 < 最新        → 需要更新
  否则                → 无需更新
```

安装完成后会重新查询版本，并把 `Lang/config.json` 的 `lang` 写入 `LLC_zh-CN`。

## 目录结构

```
src/
├── main.rs       入口、自检模式、图标
├── lib.rs        库目标（供集成测试调用真实实现）
├── app.rs        应用状态、安装流程编排
├── ui.rs         侧边栏、三个页面
├── theme.rs      配色常量、系统中文字体加载
├── version.rs    汉化版本检测
├── locate.rs     游戏目录定位
├── download.rs   GitHub release 查询、多线程分块下载
├── extract.rs    7z 解压、字体安装、完整性校验
└── platform.rs   Wine/CrossOver 检测
assets/
├── LLCCN-Font.7z        内嵌字体包（与原版逐字节一致）
├── 7z-macos.xz          内置 7z（macOS）
├── 7za-windows.xz       内置 7za（Windows）
├── banchen123.icns      macOS 图标
├── banchen123.ico       Windows 图标
└── icon_512.png         应用运行时图标
tests/
├── extract_test.rs          字体包完整性 + 真实 7z 解压 + 截断包校验
├── range_download_test.rs   本地 Range 服务器驱动的分块下载与取消测试
├── download_test.rs         联网测试（默认 #[ignore]）
└── range_server.py          支持 Range 与限速的测试用 HTTP 服务
```

## 说明

- 汉化资源来自 [LocalizeLimbusCompany](https://github.com/LocalizeLimbusCompany/LocalizeLimbusCompany) 项目
- 本工具只安装语言包，不包含也不分发游戏本体
- 内嵌的字体包为上游汉化组提供的 Sarasa Gothic 修改版

## License

MIT（代码部分）
