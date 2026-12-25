use std::fs;
use std::path::{Path, PathBuf};

const GAME_EXE: &str = "LimbusCompany.exe";
const MAX_SCAN_DEPTH: usize = 5;

/// 判断目录是否为有效的 Limbus Company 游戏根目录
pub fn is_valid_game_dir(dir: &Path) -> bool {
    dir.is_dir() && dir.join(GAME_EXE).is_file()
}

/// 常规路径快速查找（支持 macOS Steam、CrossOver Bottles、Windows/Linux）
pub fn find_game_standard() -> Option<PathBuf> {
    let candidates = standard_candidates();
    candidates.into_iter().find(|p| is_valid_game_dir(p))
}

/// 全盘强力扫描（先查常规路径，再按去重后的根目录递归）
pub fn find_game_full_scan() -> Option<PathBuf> {
    if let Some(found) = find_game_standard() {
        return Some(found);
    }

    for root in scan_roots() {
        if let Some(found) = search_recursive(&root, MAX_SCAN_DEPTH, 0) {
            return Some(found);
        }
    }

    None
}

fn standard_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            // 原生 Steam 路径
            paths.push(home.join("Library/Application Support/Steam/steamapps/common/Limbus Company"));

            // CrossOver Bottles 路径
            let bottles_dir = home.join("Library/Application Support/CrossOver/Bottles");
            if let Ok(entries) = fs::read_dir(&bottles_dir) {
                for entry in entries.flatten() {
                    let drive_c = entry.path().join("drive_c");
                    if drive_c.is_dir() {
                        paths.push(drive_c.join("Program Files (x86)/Steam/steamapps/common/Limbus Company"));
                        paths.push(drive_c.join("Program Files/Steam/steamapps/common/Limbus Company"));
                        paths.push(drive_c.join("Steam/steamapps/common/Limbus Company"));
                    }
                }
            }

            // Whisky / Wineskin / 常见 Wine Prefix 路径
            let whisky_dir = home.join("Library/Containers/com.isaacmarovitz.Whisky/Bottles");
            if let Ok(entries) = fs::read_dir(&whisky_dir) {
                for entry in entries.flatten() {
                    let drive_c = entry.path().join("drive_c");
                    if drive_c.is_dir() {
                        paths.push(drive_c.join("Program Files (x86)/Steam/steamapps/common/Limbus Company"));
                        paths.push(drive_c.join("Program Files/Steam/steamapps/common/Limbus Company"));
                    }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for letter in b'C'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.exists() {
                paths.push(root.join("Program Files (x86)\\Steam\\steamapps\\common\\Limbus Company"));
                paths.push(root.join("Program Files\\Steam\\steamapps\\common\\Limbus Company"));
                paths.push(root.join("SteamLibrary\\steamapps\\common\\Limbus Company"));
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            paths.push(home.join(".steam/steam/steamapps/common/Limbus Company"));
            paths.push(home.join(".local/share/Steam/steamapps/common/Limbus Company"));
        }
    }

    paths
}

fn scan_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut roots = Vec::new();
        // 先扫用户目录（命中率最高）
        if let Some(home) = dirs::home_dir() {
            roots.push(home);
        }
        // 再扫外置卷（跳过指向 / 的符号链接 Macintosh HD）
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Ok(meta) = fs::symlink_metadata(&path) {
                    if !meta.file_type().is_symlink() {
                        roots.push(path);
                    }
                }
            }
        }
        roots
    }

    #[cfg(target_os = "windows")]
    {
        let mut roots = Vec::new();
        for letter in b'C'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.exists() {
                roots.push(root);
            }
        }
        roots
    }

    #[cfg(target_os = "linux")]
    {
        let mut roots = Vec::new();
        if let Some(home) = dirs::home_dir() {
            roots.push(home);
        }
        roots.push(PathBuf::from("/mnt"));
        roots.push(PathBuf::from("/media"));
        roots
    }
}

fn should_skip_dir(name: &str) -> bool {
    name.starts_with('.')
        || name.starts_with('$')
        || matches!(
            name,
            "System"
                | "Windows"
                | "ProgramData"
                | "Caches"
                | "node_modules"
                | "target"
                | ".Trash"
                | "Photos Library.photoslibrary"
        )
}

fn search_recursive(dir: &Path, max_depth: usize, depth: usize) -> Option<PathBuf> {
    if depth > max_depth {
        return None;
    }

    if is_valid_game_dir(dir) {
        return Some(dir.to_path_buf());
    }

    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if should_skip_dir(&name_str) {
            continue;
        }
        if let Some(found) = search_recursive(&path, max_depth, depth + 1) {
            return Some(found);
        }
    }

    None
}
