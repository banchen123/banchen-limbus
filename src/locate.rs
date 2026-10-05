// 游戏目录定位：对齐原 C# 版 SearchGame / SearchDirectoryRecursive

use std::path::{Path, PathBuf};

pub const TARGET_EXE: &str = "LimbusCompany.exe";
pub const GAME_DIR_NAME: &str = "Limbus Company";

/// 查找游戏根目录。full_scan 为 true 时执行全盘递归搜索。
///
/// 返回 (游戏目录, 是否使用了全盘扫描)
pub fn find_game(full_scan: bool, mut on_progress: impl FnMut(&str)) -> Option<PathBuf> {
    on_progress("正在查找游戏目录...");

    for p in candidate_paths() {
        if is_game_dir(&p) {
            return Some(p);
        }
    }

    if !full_scan {
        return None;
    }

    on_progress("未在常见位置找到，正在全盘扫描（可能较慢）...");
    for root in scan_roots() {
        if let Some(found) = search_recursive(&root, TARGET_EXE, 5, 0) {
            return Some(found);
        }
    }

    None
}

/// 校验某个目录是否是游戏根目录
pub fn is_game_dir(dir: &Path) -> bool {
    dir.is_dir() && dir.join(TARGET_EXE).is_file()
}

/// 各平台常见安装位置，顺序与原版一致
fn candidate_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();

    if cfg!(target_os = "windows") {
        // 原版遍历所有就绪盘符，这里覆盖系统盘 + 常见数据盘
        for letter in ["C", "D", "E", "F", "G"] {
            for pf in ["Program Files (x86)", "Program Files"] {
                paths.push(PathBuf::from(format!(
                    r"{letter}:\{pf}\Steam\steamapps\common\{GAME_DIR_NAME}"
                )));
            }
        }
    } else if cfg!(target_os = "macos") {
        if let Some(home) = dirs::home_dir() {
            paths.push(
                home.join("Library/Application Support/Steam/steamapps/common")
                    .join(GAME_DIR_NAME),
            );

            // CrossOver 瓶：原版会遍历所有 bottle 的 drive_c
            let bottles = home.join("Library/Application Support/CrossOver/Bottles");
            if let Ok(entries) = std::fs::read_dir(&bottles) {
                for e in entries.flatten() {
                    let drive_c = e.path().join("drive_c");
                    if drive_c.is_dir() {
                        for pf in ["Program Files (x86)", "Program Files"] {
                            paths.push(drive_c.join(pf).join("Steam/steamapps/common").join(GAME_DIR_NAME));
                        }
                    }
                }
            }
        }
    } else if let Some(home) = dirs::home_dir() {
        paths.push(home.join(".steam/steam/steamapps/common").join(GAME_DIR_NAME));
        paths.push(home.join(".local/share/Steam/steamapps/common").join(GAME_DIR_NAME));
    }

    paths
}

/// 全盘扫描的根目录列表
fn scan_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    if cfg!(target_os = "windows") {
        for letter in ["C", "D", "E", "F", "G"] {
            roots.push(PathBuf::from(format!(r"{letter}:\")));
        }
    } else if cfg!(target_os = "macos") {
        if let Ok(entries) = std::fs::read_dir("/Volumes") {
            for e in entries.flatten() {
                roots.push(e.path());
            }
        }
        roots.push(PathBuf::from("/Users"));
        roots.push(PathBuf::from("/"));
    } else {
        roots.push(PathBuf::from("/"));
    }

    roots
}

/// 递归查找包含目标文件的目录。
/// 原版会跳过 . 和 $ 开头、以及 System/Windows/ProgramData 目录。
fn search_recursive(dir: &Path, target: &str, max_depth: u32, depth: u32) -> Option<PathBuf> {
    if depth > max_depth {
        return None;
    }

    if dir.join(target).is_file() {
        return Some(dir.to_path_buf());
    }

    if depth == max_depth {
        return None;
    }

    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        // 对齐原版：静默忽略无权限等错误
        Err(_) => return None,
    };

    // 先收集再递归，避免持有目录句柄
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.')
            || name.starts_with('$')
            || name == "System"
            || name == "Windows"
            || name == "ProgramData"
        {
            continue;
        }
        subdirs.push(path);
    }

    for sub in subdirs {
        if let Some(found) = search_recursive(&sub, target, max_depth, depth + 1) {
            return Some(found);
        }
    }

    None
}
