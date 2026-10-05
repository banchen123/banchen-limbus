#!/bin/bash
# 打包脚本：构建 macOS 与 Windows 两个平台的自包含产物
#
# 两个平台对构建环境的要求不同，这里分开处理：
#   · macOS：PATH 里**不能有 /opt/homebrew/bin**，否则会动态链接到
#     Homebrew 的 liblzma —— 发给别人后直接打不开。
#   · Windows：PATH 里**必须有 /opt/homebrew/bin**，否则找不到
#     x86_64-w64-mingw32-gcc。
set -euo pipefail
cd "$(dirname "$0")"

WS="$(cd .. && pwd)"
export RUSTUP_HOME="$WS/.rustup-home"
export CARGO_HOME="$WS/.cargo-home"
export CARGO_TARGET_DIR="$WS/.cargo-target"

OUT="$WS/11111"
VER="v1.0.0"
# 产物名带版本号：Windows 与 macOS 都会按**路径**缓存图标，
# 覆盖同名文件时系统可能仍显示旧图标。
APP_NAME="banchen123-$VER.app"
EXE_NAME="banchen123-windows-x64-$VER.exe"

build_mac() {
    echo "==> 构建 macOS 版"
    export PATH="$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    export PKG_CONFIG_ALL_STATIC=1
    cargo build --release

    local bin="$CARGO_TARGET_DIR/release/banchen-limbus"

    local bad
    bad=$(otool -L "$bin" | tail -n +2 | grep -vE "^\s+/System/|^\s+/usr/lib/" | grep -v '^$' || true)
    if [ -n "$bad" ]; then
        echo "❌ macOS 版存在外部依赖，不能分发："; echo "$bad"; exit 1
    fi
    echo "    ✅ 仅依赖系统库"

    local app="$OUT/$APP_NAME"
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    # 内部可执行文件名不能等于精简模式触发名（Banchen123），否则 GUI 会被误判
    cp "$bin" "$app/Contents/MacOS/banchen-limbus"
    chmod +x "$app/Contents/MacOS/banchen-limbus"
    cp assets/banchen123.icns "$app/Contents/Resources/banchen123.icns"
    cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>banchen-limbus</string>
    <key>CFBundleIconFile</key><string>banchen123</string>
    <key>CFBundleIdentifier</key><string>com.banchen.banchen123-limbus</string>
    <key>CFBundleName</key><string>banchen123 の汉化工具</string>
    <key>CFBundleDisplayName</key><string>banchen123 の汉化工具</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>1.0.0</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>LSMinimumSystemVersion</key><string>10.15</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
</dict>
</plist>
PLIST
    xattr -cr "$app" 2>/dev/null || true
    echo "    ✅ $app"
}

build_win() {
    echo "==> 构建 Windows 版"
    export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    cargo build --release --target x86_64-pc-windows-gnu

    local exe="$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/banchen-limbus.exe"

    local bad
    bad=$(x86_64-w64-mingw32-objdump -p "$exe" | grep "DLL Name" \
          | grep -iE "libgcc|libstdc|libwinpthread|mingw" || true)
    if [ -n "$bad" ]; then
        echo "❌ Windows 版依赖了 mingw 运行时，别的电脑上会缺 DLL："; echo "$bad"; exit 1
    fi
    echo "    ✅ 仅依赖系统 DLL"

    # 校验图标资源确实嵌入（曾经因 build.rs 的 cfg 判断取不到目标平台而静默失败）
    local icons
    icons=$(python3 - "$exe" <<'PY'
import sys, struct
d = open(sys.argv[1], 'rb').read()
pe = struct.unpack('<I', d[0x3c:0x40])[0]
nsec = struct.unpack('<H', d[pe+6:pe+8])[0]
optsz = struct.unpack('<H', d[pe+20:pe+22])[0]
opt = pe + 24
ddoff = opt + (112 if struct.unpack('<H', d[opt:opt+2])[0] == 0x20b else 96)
rsrc_rva = struct.unpack('<I', d[ddoff+16:ddoff+20])[0]
sec = opt + optsz
off = None
for i in range(nsec):
    e = sec + i*40
    vsz, va, rsz, roff = struct.unpack('<IIII', d[e+8:e+24])
    if va <= rsrc_rva < va + vsz:
        off = roff + (rsrc_rva - va); break
if off is None:
    print(0); raise SystemExit
nnamed, nid = struct.unpack('<HH', d[off+12:off+16])
n = 0
for i in range(nid):
    nidv = struct.unpack('<I', d[off+16+i*8:off+20+i*8])[0] & 0x7fffffff
    if nidv == 3:
        n += 1
print(n)
PY
)
    if [ "$icons" = "0" ]; then
        echo "❌ Windows 版没有嵌入图标资源"; exit 1
    fi
    echo "    ✅ 图标已嵌入（ICON 资源组存在）"

    cp "$exe" "$OUT/$EXE_NAME"
    echo "    ✅ $OUT/$EXE_NAME"
}

mkdir -p "$OUT"
# 清掉旧产物，避免新旧文件名混在一起
rm -rf "$OUT"/banchen123*.app "$OUT"/banchen123*.exe "$OUT"/.DS_Store 2>/dev/null || true

case "${1:-all}" in
    mac) build_mac ;;
    win) build_win ;;
    all) build_mac; build_win ;;
    *) echo "用法: ./package.sh [mac|win|all]"; exit 1 ;;
esac

echo
echo "==> 交付清单"
find "$OUT" -type f | sed "s|$OUT/||" | sort
