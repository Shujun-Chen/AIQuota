#!/bin/bash
# AIQuota — build a runnable .app with plain swiftc (CommandLineTools only, no Xcode).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_NAME="AIQuota"
APP="$ROOT/$APP_NAME.app"
BUILD="$ROOT/.build"
SDK="${AIQUOTA_SDK:-/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk}"
TARGET="arm64-apple-macos26.0"

if [[ ! -d "$SDK" ]]; then
    echo "error: SDK not found at $SDK" >&2
    exit 1
fi
if ! command -v swiftc >/dev/null 2>&1; then
    echo "error: swiftc not found (install Command Line Tools)" >&2
    exit 1
fi

echo "==> SDK:    $SDK"
echo "==> Target: $TARGET"

rm -rf "$BUILD" "$APP"
mkdir -p "$BUILD" "$APP/Contents/MacOS" "$APP/Contents/Resources"

echo "==> Compiling Swift sources"
swiftc \
    -O \
    -whole-module-optimization \
    -swift-version 6 \
    -sdk "$SDK" \
    -target "$TARGET" \
    -module-name AIQuota \
    -parse-as-library \
    -Xlinker -dead_strip \
    "$ROOT"/Sources/*.swift \
    -o "$BUILD/$APP_NAME"

echo "==> Assembling bundle"
cp "$BUILD/$APP_NAME" "$APP/Contents/MacOS/$APP_NAME"
chmod +x "$APP/Contents/MacOS/$APP_NAME"
cp "$ROOT/Info.plist" "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

if [[ -f "$ROOT/AppIcon.icns" ]]; then
    cp "$ROOT/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
fi

echo "==> Ad-hoc code signing"
codesign --force --sign - --timestamp=none "$APP"
codesign --verify --verbose=1 "$APP" >/dev/null 2>&1 && echo "    signature verified"

echo "==> Compiling CLI"
# 独立 CLI：只编译取数所需的核心文件，不含 App.swift（其 @main 会和 CLI 的 @main 冲突）。
swiftc \
    -O \
    -whole-module-optimization \
    -swift-version 6 \
    -sdk "$SDK" \
    -target "$TARGET" \
    -parse-as-library \
    -Xlinker -dead_strip \
    "$ROOT"/Sources/Models.swift \
    "$ROOT"/Sources/Credentials.swift \
    "$ROOT"/Sources/Formatters.swift \
    "$ROOT"/Sources/Providers.swift \
    "$ROOT"/SourcesCLI/main.swift \
    -o "$BUILD/aiquota-cli"

CLI_DIR="$HOME/.minimax/aiQuota/bin"
mkdir -p "$CLI_DIR"
cp "$BUILD/aiquota-cli" "$CLI_DIR/aiquota-cli"
chmod +x "$CLI_DIR/aiquota-cli"

echo
echo "Built: $APP"
echo "CLI:   $CLI_DIR/aiquota-cli"
echo "Run:   open \"$APP\""
