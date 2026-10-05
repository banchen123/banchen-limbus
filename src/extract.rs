// 解压：内嵌官方 7z + 完整性校验
//
// 设计要点：
//   1. **内嵌官方 7z 二进制**（macOS / Windows 各一份，xz 压缩存放）。
//      Rust 的 7z 库解上游汉化包会静默漏掉末尾 6 个文件且不报错，
//      Wine 环境也常常不自带 7z，所以必须内置。
//   2. 调用子进程时用 `Command::output()` 一次性读走 stdout/stderr。
//      原 C# 版用 RedirectStandardError + WaitForExit 后再读，管道写满会死锁 ——
//      output() 由标准库负责排空管道，不存在这个问题。
//   3. 解压前做完整性校验：截断的包在 7z 库眼里也能"成功"解出半个。

use std::fs::File;
use std::path::Path;

/// 内嵌的字体包（与原版完全一致的二进制，未做任何修改）
pub const FONT_ARCHIVE: &[u8] = include_bytes!("../assets/LLCCN-Font.7z");

/// 内嵌的 7z 二进制（xz 压缩存放，运行时解出）。
///
/// 为什么必须内置：Rust 的 7z 解压库在解上游汉化包时会**静默漏掉末尾
/// 若干文件**（实测 2342 个里少 6 个），而且不报错。外挂一份官方 7z
/// 才能保证解压结果与官方一致。
///
/// Wine 场景尤其重要：那不是 Windows 环境，很多 Wine 发行版不自带 7z，
/// 只能靠内置的这份。
static SEVEN_Z_MACOS_XZ: &[u8] = include_bytes!("../assets/7z-macos.xz");
static SEVEN_Z_WINDOWS_XZ: &[u8] = include_bytes!("../assets/7za-windows.xz");

/// 解出可用的 7z 可执行文件路径。优先选择与当前平台匹配的那一份。
fn extract_seven_zip() -> Result<std::path::PathBuf, String> {
    // 选择哪一份 7z：关键是**运行环境**而不是编译目标。
    //
    // Wine 场景踩过坑：Wine 里 `cfg!(target_os = "windows")` 仍为 false，
    // 于是解出 macOS 的 Mach-O 二进制，而 Wine 只能执行 PE，结果解压失败、
    // 悄悄回退到有漏文件 bug 的 Rust 库 —— 表现为"没更新成功"。
    // 因此只要检测到 Wine，就必须用 Windows 版的 7za.exe。
    let use_windows_bin = cfg!(target_os = "windows") || crate::platform::is_wine();

    let (bytes, name, need_exec) = if use_windows_bin {
        (SEVEN_Z_WINDOWS_XZ, "7za.exe", false)
    } else {
        (SEVEN_Z_MACOS_XZ, "7z", true)
    };

    let dir = std::env::temp_dir().join("banchen-limbus-tools");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建工具目录失败: {e}"))?;
    let out = dir.join(name);

    // 已解出且体积正常就直接复用
    let ok_existing = std::fs::metadata(&out)
        .map(|m| m.len() > 100_000)
        .unwrap_or(false);
    if !ok_existing {
        let mut dec = xz2::read::XzDecoder::new(bytes);
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut dec, &mut buf)
            .map_err(|e| format!("解出 7z 工具失败: {e}"))?;
        std::fs::write(&out, &buf).map_err(|e| format!("写入 7z 工具失败: {e}"))?;
    }

    // Unix 下需要可执行位
    #[cfg(unix)]
    if need_exec {
        use std::os::unix::fs::PermissionsExt;
        let mut perm = std::fs::metadata(&out)
            .map_err(|e| e.to_string())?
            .permissions();
        perm.set_mode(0o755);
        std::fs::set_permissions(&out, perm).map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    let _ = need_exec;

    Ok(out)
}

/// 用外挂 7z 解压，返回实际解出的文件数。
///
/// 会依次尝试两种参数组合，因为「覆盖已有文件」在部分环境下会被系统拒绝：
///   1. 覆盖所有（-aoa）+ 恢复文件属性 + UTF-8 文件名
///   2. 覆盖所有（-aoa）但不还原属性（-aos 的替代：去掉 -saa）
///
/// 另外**不能把 7z 的报错文本原样丢给用户** —— 它会把上百个文件的
/// "Cannot delete output file" 全列出来，界面被刷屏且看不出重点。
/// 这里把它归类成一句人话。
fn extract_with_binary(
    archive: &Path,
    dest: &Path,
    mut on_progress: impl FnMut(&str),
) -> Result<usize, String> {
    let bin = extract_seven_zip()?;

    // 两套参数：先试最完整的，失败再试精简的
    let attempts: [&[&str]; 2] = [
        &["-aoa", "-sccUTF-8", "-saa", "-snl"],
        &["-aoa", "-sccUTF-8"],
    ];

    let mut last: Option<String> = None;

    for (i, extra) in attempts.iter().enumerate() {
        on_progress(if i == 0 {
            "正在解压..."
        } else {
            "正在解压（兼容模式）..."
        });

        let mut cmd = std::process::Command::new(&bin);
        cmd.arg("x").arg("-y");
        for a in extra.iter() {
            cmd.arg(a);
        }
        cmd.arg(format!("-o{}", dest.display()));
        cmd.arg(archive);

        let output = cmd
            .output()
            .map_err(|e| format!("无法启动内置 7z: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let combined = format!("{stderr}\n{stdout}");

        // 提取 7z 的 ERROR 行（去重后只保留前几条用于诊断）
        let errors = collect_7z_errors(&combined);

        if output.status.success() && errors.iter().all(|e| is_tolerable(e)) {
            let n = count_files(dest);
            if n > 0 {
                return Ok(n);
            }
        }

        last = Some(summarize_7z_failure(&errors, dest, dest_is_writable(dest)));
    }

    Err(last.unwrap_or_else(|| "解压失败，原因未知".to_string()))
}

/// 从 7z 输出里提取 ERROR 行（去重）
fn collect_7z_errors(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("ERROR") || l.starts_with("WARNING") {
            // 相同类型的错误只保留一条，避免上百行刷屏
            let kind = l.split(':').take(2).collect::<Vec<_>>().join(":");
            if !out.iter().any(|e| e.starts_with(&kind)) {
                out.push(l.to_string());
            }
        }
    }
    out
}

/// 这些错误可以容忍：只是属性没设上，文件内容已经写好了
fn is_tolerable(e: &str) -> bool {
    let low = e.to_ascii_lowercase();
    low.contains("set file attribute")
        || low.contains("cannot set attribute")
        || low.contains("can not set")
}

/// 判断目标目录是否可写 —— 用来区分"没权限"和"被占用"
fn dest_is_writable(dest: &Path) -> bool {
    let probe = dest.join(".banchen_write_probe");
    match std::fs::write(&probe, b"x") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 把 7z 的一堆报错归类成一句人话
fn summarize_7z_failure(errors: &[String], dest: &Path, writable: bool) -> String {
    let joined = errors.join(" ").to_ascii_lowercase();

    if joined.contains("cannot delete output file") || joined.contains("operation not permitted") {
        if writable {
            return "解压失败：目标目录里有文件无法被覆盖（可能被游戏或 Steam 占用）。\
                    请先退出游戏再重试。"
                .to_string();
        }
        return format!(
            "解压失败：没有写入权限，无法修改游戏目录。\n\
             目标目录：{}\n\
             请尝试用管理员权限运行，或检查该目录是否被系统保护。",
            dest.display()
        );
    }

    if joined.contains("no space") {
        return "解压失败：磁盘空间不足。".to_string();
    }
    if joined.contains("not supported") || joined.contains("unsupported") {
        return "解压失败：压缩包使用了不支持的算法。".to_string();
    }

    if errors.is_empty() {
        return "解压失败，但 7z 没有给出具体原因，请重试。".to_string();
    }

    // 兜底：只给第一条，避免刷屏
    format!("解压失败：{}", errors[0])
}

/// 用纯 Rust 库解压（兜底）。返回文件数。
fn extract_with_lib(
    archive: &Path,
    dest: &Path,
    mut on_progress: impl FnMut(&str),
) -> Result<usize, String> {
    on_progress("正在解压（内置库）...");
    sevenz_rust2::decompress_file(archive, dest).map_err(|e| format!("7z 解压失败: {e}"))?;
    Ok(count_files(dest))
}

/// 解压完成后核对结果是否完整。
///
/// Rust 库的漏文件 bug 不报错，只能靠"解出的文件数明显偏少"来发现。
/// 这里拿压缩包头部记录的条目数做基准（7z 库读得到），
/// 差距超过阈值就明确报错，而不是让用户看到"装了一半"。
pub fn verify_extract_result(archive: &Path, dest: &Path) -> Result<usize, String> {
    let got = count_files(dest);
    if got == 0 {
        return Err("解压后没有得到任何文件，请重试".to_string());
    }

    // 规范化权限：7z 会把压缩包内记录的 unix 权限原样还原，
    // 上游包里有些文件是 0600（仅属主可读写）。跨用户/跨 Wine 访问时
    // 可能因此读不到，统一放开为 0644 更稳妥。
    normalize_permissions(dest);

    // 读压缩包内的**文件**条目数作为基准。
    // 注意不能拿总条目数比 —— 7z 的条目包含目录，
    // 拿它跟"解出的文件数"比会永远差一截，变成误报。
    if let Ok(expected_files) = sevenz_file_count(archive) {
        if expected_files > 0 && got < expected_files {
            return Err(format!(
                "解压结果不完整：压缩包内有 {expected_files} 个文件，实际只解出 {got} 个。\
                 内置 7z 可能未能运行，请反馈此问题。"
            ));
        }
    }

    Ok(got)
}

/// 把解压出来的文件权限统一为 0644（目录 0755）。
///
/// 上游 7z 包内记录了 unix 权限，有些是 0600。虽然当前用户能读，
/// 但在 Wine / 多用户场景下容易出问题，统一放宽更稳。
fn normalize_permissions(dest: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fn walk(dir: &Path) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
                    walk(&p);
                } else if let Ok(meta) = std::fs::metadata(&p) {
                    // 已有可执行位的保留（例如 .so / .dll 不需要，但别误伤）
                    let mode = meta.permissions().mode();
                    let want = if mode & 0o111 != 0 { 0o755 } else { 0o644 };
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(want));
                }
            }
        }
        walk(dest);
    }
    #[cfg(not(unix))]
    let _ = dest;
}

/// 读取 7z 头部记录的**文件**条目数（目录不计），用于核对解压结果。
fn sevenz_file_count(archive: &Path) -> Result<usize, String> {
    let f = File::open(archive).map_err(|e| e.to_string())?;
    let reader = sevenz_rust2::SevenZReader::new(
        std::io::BufReader::new(f),
        sevenz_rust2::Password::empty(),
    )
    .map_err(|e| format!("读取压缩包失败: {e}"))?;

    let n = reader
        .archive()
        .files
        .iter()
        .filter(|e| e.has_stream || e.size > 0) // 目录通常没有数据流且 size=0
        .count();
    Ok(n)
}

/// 递归统计文件数
fn count_files(dir: &Path) -> usize {
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                n += count_files(&p);
            } else {
                n += 1;
            }
        }
    }
    n
}

/// 解压 7z 到目标目录，返回解出的文件数。
///
/// 策略：**先用内置的官方 7z**，失败或结果明显异常时再退回 Rust 库。
/// 反过来做不行 —— Rust 库会「成功」但漏文件，两者都跑一遍才能发现。
pub fn extract_7z(
    archive: &Path,
    dest: &Path,
    mut on_progress: impl FnMut(&str),
) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("创建目标目录失败: {e}"))?;
    if !archive.is_file() {
        return Err(format!("压缩包不存在: {}", archive.display()));
    }

    // 优先用内置的官方 7z
    let bin_err: String = match extract_with_binary(archive, dest, &mut on_progress) {
        Ok(n) if n > 0 => return Ok(()),
        Ok(_) => "内置 7z 未解出任何文件".to_string(),
        Err(e) => e,
    };

    // 兜底：纯 Rust 库。
    // 注意这个库对多文件包会**静默漏掉末尾若干文件**，所以只作为最后手段，
    // 并且在它之后仍要做结果完整性检查（见 verify_extract_result）。
    extract_with_lib(archive, dest, &mut on_progress)?;

    // 记录警告：结果可能不完整，交给上层校验
    eprintln!("警告：内置 7z 不可用（{bin_err}），已回退到内置库，结果可能不完整");
    Ok(())
}

/// 解压内嵌的字体包到游戏目录。
///
/// 字体包内只有 1 个文件，Rust 库能正确处理（那个漏文件的 bug 只在
/// 多文件包上出现），但为了一致性仍走同一条解压路径。
pub fn install_embedded_font(
    game_dir: &Path,
    mut on_progress: impl FnMut(&str),
) -> Result<(), String> {
    on_progress("正在安装字体...");

    let tmp = temp_file("LLCCN-Font", "7z");
    {
        let mut f = File::create(&tmp).map_err(|e| format!("创建临时文件失败: {e}"))?;
        std::io::Write::write_all(&mut f, FONT_ARCHIVE)
            .map_err(|e| format!("写入字体包失败: {e}"))?;
        std::io::Write::flush(&mut f).map_err(|e| format!("刷新字体包失败: {e}"))?;
    }

    let result = extract_7z(&tmp, game_dir, &mut on_progress);
    let _ = std::fs::remove_file(&tmp);
    result
}

/// 按扩展名分发解压（对齐原版 ExtractArchive 的行为）
pub fn extract_auto(
    archive: &Path,
    dest: &Path,
    on_progress: impl FnMut(&str),
) -> Result<(), String> {
    let ext = archive
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "7z" => extract_7z(archive, dest, on_progress),
        "zip" => Err(
            "上游这次只提供了 .zip 包。本工具优先下载 .7z；\
             若持续出现此提示请反馈。"
                .to_string(),
        ),
        other => Err(format!("不支持的文件格式: .{other}")),
    }
}

/// 生成一个临时文件路径
fn temp_file(stem: &str, ext: &str) -> std::path::PathBuf {
    let mut name = String::from(stem);
    name.push('_');
    name.push_str(&crate::app::random_hex(8));
    name.push('.');
    name.push_str(ext);

    let dir = std::env::temp_dir().join("banchen-limbus");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(name)
}

// ==================== 完整性校验 ====================

/// 7z 文件头魔数
const MAGIC_7Z: [u8; 6] = [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C];
/// zip 文件头魔数
const MAGIC_ZIP: [u8; 4] = [0x50, 0x4B, 0x03, 0x04];

/// 解压前的完整性校验。
///
/// 为什么必须做：7z / zip 解压库在遇到**截断的压缩包**时通常不报错，
/// 而是尽力解出能解的部分。结果是命令「成功」返回、游戏目录出现了一堆
/// 文件，但汉化其实只装了一半 —— 表现为"路径出现了却没装成功"。
///
/// 这里逐项检查：文件存在 → 体积合理 → 魔数正确 → 尾部结构完整。
pub fn verify_archive(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("无法读取下载的文件: {e}"))?;
    let size = meta.len();

    // 1. 体积下限：正常汉化包 2MB 以上，明显过小说明下载被中途掐断
    if size < 1024 * 512 {
        return Err(format!(
            "下载的汉化包不完整（仅 {} 字节），请重试",
            size
        ));
    }

    let mut head = [0u8; 8];
    {
        use std::io::Read;
        let mut f = File::open(path).map_err(|e| format!("无法打开下载的文件: {e}"))?;
        f.read_exact(&mut head)
            .map_err(|_| "下载的文件过小，无法识别格式".to_string())?;
    }

    if head[..6] == MAGIC_7Z {
        verify_7z_tail(path, size)
    } else if head[..4] == MAGIC_ZIP {
        verify_zip_tail(path, size)
    } else {
        Err(format!(
            "下载的文件不是有效的压缩包（文件头: {:02X?}）",
            &head[..4]
        ))
    }
}

/// 7z 的次头部（Next Header）在文件尾部有一个指向它的偏移量。
/// 校验该偏移量落在文件内，可以识别出绝大多数截断文件。
fn verify_7z_tail(path: &Path, size: u64) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};

    // 7z 的签名头固定 32 字节，其中偏移 12 处是 NextHeaderOffset(8) + NextHeaderSize(8)
    let mut f = File::open(path).map_err(|e| format!("无法打开文件: {e}"))?;
    let mut sig = [0u8; 32];
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    f.read_exact(&mut sig).map_err(|e| e.to_string())?;

    let next_offset = u64::from_le_bytes(sig[12..20].try_into().unwrap());
    let next_size = u64::from_le_bytes(sig[20..28].try_into().unwrap());

    // 数据区起点 = 32 + next_offset，再加上 next_size 就是文件应有的最小长度
    let needed = 32u64
        .saturating_add(next_offset)
        .saturating_add(next_size);

    if needed > size {
        return Err(format!(
            "下载的汉化包不完整：需要 {} 字节，实际只有 {} 字节，请重试",
            needed, size
        ));
    }
    Ok(())
}

/// zip 的中央目录在尾部，检查文件尾是否存在 EOCD 标记。
fn verify_zip_tail(path: &Path, size: u64) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};

    // EOCD 至少 22 字节，注释最长 65535
    let tail_len = (size.min(66_000)) as usize;
    let start = size - tail_len as u64;

    let mut buf = vec![0u8; tail_len];
    let mut f = File::open(path).map_err(|e| format!("无法打开文件: {e}"))?;
    f.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;

    // 从后往前找 "PK\x05\x06"
    let found = buf
        .windows(4)
        .rev()
        .any(|w| w == [0x50, 0x4B, 0x05, 0x06]);

    if !found {
        return Err("下载的 zip 不完整（找不到结尾记录），请重试".to_string());
    }
    Ok(())
}

// ==================== 语言配置 ====================

/// 把游戏的语言配置指向汉化目录。
///
/// 复原 LLC_MOD_Toolbox 的 `WriteLCBLangConfig`：
/// 安装完成后读取 `LimbusCompany_Data/Lang/config.json`，
/// 把其中的 `lang` 字段改成目标语言再写回。
///
/// 这一步不能省 —— 游戏是按这个字段决定加载哪个语言目录的，
/// 只解压文件而不改配置，游戏可能仍在读旧语言。
pub fn write_lang_config(game_dir: &Path, lang: &str) -> Result<(), String> {
    let config_path = game_dir
        .join("LimbusCompany_Data")
        .join("Lang")
        .join("config.json");

    // 配置不存在时按最小结构新建，而不是直接失败
    let mut obj: serde_json::Value = if config_path.is_file() {
        let text = std::fs::read_to_string(&config_path)
            .map_err(|e| format!("读取语言配置失败: {e}"))?;
        serde_json::from_str(&text)
            .unwrap_or_else(|_| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };

    if !obj.is_object() {
        obj = serde_json::json!({});
    }

    obj["lang"] = serde_json::Value::String(lang.to_string());

    let text = serde_json::to_string_pretty(&obj)
        .map_err(|e| format!("序列化语言配置失败: {e}"))?;
    std::fs::write(&config_path, text)
        .map_err(|e| format!("写入语言配置失败: {e}"))?;

    Ok(())
}
