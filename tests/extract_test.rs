// 集成测试：验证真实的 7z 解压能力
//
// 运行方式：
//   cargo test --release
//
// 这个测试会真正解开内嵌的 9.18MB 字体包，确认：
//   1. LZMA2 算法被正确支持（原版内嵌字体包用的就是 LZMA2:24）
//   2. 解出的 TTF 字节数与压缩包内记录一致（23870096 字节）
//   3. 输出是一个合法 TTF（首 4 字节为 0x00010000 或 'ttcf'）

use std::path::PathBuf;

/// 字体包内记录的原始 TTF 字节数
const EXPECTED_TTF_SIZE: usize = 23_870_096;

/// 内嵌字体包必须与原文件逐字节一致
const EXPECTED_ARCHIVE_SIZE: usize = 9_625_672;

#[test]
fn embedded_font_archive_is_unmodified() {
    let archive = include_bytes!("../assets/LLCCN-Font.7z");

    assert_eq!(
        archive.len(),
        EXPECTED_ARCHIVE_SIZE,
        "内嵌字体包大小与原文件不一致，说明文件被改动过"
    );

    // 7z magic: 37 7A BC AF 27 1C
    assert_eq!(
        &archive[..6],
        &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C],
        "内嵌字体包不是合法的 7z 文件"
    );

    // 与原始文件的 MD5 比对（4fe0b5bb15dc232f44ecc125af01fc72）
    let digest = md5_hex(archive);
    assert_eq!(
        digest, "4fe0b5bb15dc232f44ecc125af01fc72",
        "内嵌字体包 MD5 与原始文件不一致"
    );
}

/// 纯 Rust 实现的 MD5，仅用于测试，避免引入额外依赖
fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) =
        (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);

    for chunk in msg.chunks(64) {
        let mut m = [0u32; 16];
        for (i, w) in chunk.chunks(4).enumerate() {
            m[i] = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        }

        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let sum = a
                .wrapping_add(f)
                .wrapping_add(K[i])
                .wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = tmp;
        }

        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for v in [a0, b0, c0, d0] {
        for byte in v.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

#[test]
fn embedded_font_archive_extracts_correctly() {
    let archive = include_bytes!("../assets/LLCCN-Font.7z");

    // 与 extract.rs 内嵌的是同一份文件
    assert_eq!(archive.len(), 9_625_672, "字体包大小与预期不符");

    let dir = std::env::temp_dir().join("banchen-limbus-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("创建测试目录失败");

    let archive_path = dir.join("font.7z");
    std::fs::write(&archive_path, archive).expect("写入临时压缩包失败");

    let out = dir.join("out");
    sevenz_rust2::decompress_file(&archive_path, &out).expect("7z 解压失败");

    let ttf = find_file(&out, "ChineseFont.ttf").expect("解压结果中缺少 ChineseFont.ttf");

    let size = std::fs::metadata(&ttf).expect("读取 TTF 元信息失败").len() as usize;
    assert_eq!(size, EXPECTED_TTF_SIZE, "TTF 字节数与压缩包记录不一致");

    // TTF 必须以 sfnt 版本号开头
    let head = std::fs::read(&ttf).expect("读取 TTF 失败")[..4].to_vec();
    assert!(
        head == [0x00, 0x01, 0x00, 0x00] || &head[..] == b"ttcf",
        "解出的文件不是合法 TTF，文件头: {head:02x?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 在目录中递归查找指定文件名的文件
fn find_file(dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(path);
        }
    }
    None
}

/// 完整性校验必须能识别出被截断的压缩包。
///
/// 回归自「下载完了但汉化没装上」：7z 库对截断包不报错，只解出部分文件，
/// 表现为路径出现了却没装成功。因此解压前必须做完整性检查。
#[test]
fn verify_archive_rejects_truncated_and_tiny_files() {
    use banchen_limbus::extract::verify_archive;

    let dir = std::env::temp_dir().join("banchen-verify-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1. 体积明显过小 —— 应被拒绝
    let tiny = dir.join("tiny.7z");
    std::fs::write(&tiny, vec![0u8; 1000]).unwrap();
    assert!(
        verify_archive(&tiny).is_err(),
        "过小的文件必须被拒绝"
    );

    // 2. 文件头不对 —— 应被拒绝
    let notarchive = dir.join("not.7z");
    std::fs::write(&notarchive, vec![0xAAu8; 600_000]).unwrap();
    assert!(
        verify_archive(&notarchive).is_err(),
        "不是压缩包的文件必须被拒绝"
    );

    // 3. 真实的 7z 被截断 —— 应被拒绝
    //    取内嵌字体包的前 40% 作为截断样本
    let full = include_bytes!("../assets/LLCCN-Font.7z");
    let cut = &full[..full.len() * 4 / 10];
    let truncated = dir.join("truncated.7z");
    std::fs::write(&truncated, cut).unwrap();
    assert!(
        verify_archive(&truncated).is_err(),
        "被截断的 7z 必须被拒绝，否则会静默解出半个包"
    );

    // 4. 完整包 —— 应通过
    let ok = dir.join("ok.7z");
    std::fs::write(&ok, full).unwrap();
    assert!(
        verify_archive(&ok).is_ok(),
        "完整的 7z 必须通过校验"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
