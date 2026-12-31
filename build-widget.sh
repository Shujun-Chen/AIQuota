#!/bin/bash
# AIQuotaWidget — standalone macOS desktop badge widget (port of Windows DSH widget).
# Independent from the menu-bar AIQuota.app; builds with swiftc + CommandLineTools only.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_NAME="AIQuotaWidget"
APP="$ROOT/$APP_NAME.app"
BUILD="$ROOT/.build-widget"
SDK="${AIQUOTA_SDK:-/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk}"
TARGET="arm64-apple-macos26.0"

if [[ ! -d "$SDK" ]]; then
    echo "error: SDK not found at $SDK" >&2
    exit 1
fi

echo "==> SDK:    $SDK"
rm -rf "$BUILD" "$APP"
mkdir -p "$BUILD" "$APP/Contents/MacOS" "$APP/Contents/Resources"

echo "==> Compiling widget Swift sources (plus shared Providers/Credentials/Formatters/Models)"
swiftc     -O     -swift-version 5     -sdk "$SDK"     -target "$TARGET"     -module-name AIQuotaWidget     -Xlinker -dead_strip     -l sqlite3     "$ROOT/Sources/Models.swift"     "$ROOT/Sources/Credentials.swift"     "$ROOT/Sources/Formatters.swift"     "$ROOT/Sources/Providers.swift"     "$ROOT"/Widget/BackdropLuma.swift     "$ROOT"/Widget/BrandIconCatalog.swift     "$ROOT"/Widget/WorkBuddyProvider.swift     "$ROOT"/Widget/BrandIcon.swift     "$ROOT"/Widget/WidgetModel.swift     "$ROOT"/Widget/TipModel.swift     "$ROOT"/Widget/BadgeStripView.swift     "$ROOT"/Widget/TipCardView.swift     "$ROOT"/Widget/WidgetStore.swift     "$ROOT"/Widget/WidgetApp.swift     "$ROOT"/Widget/WidgetMain.swift     -o "$BUILD/$APP_NAME"

echo "==> Assembling bundle"
cp "$BUILD/$APP_NAME" "$APP/Contents/MacOS/$APP_NAME"
chmod +x "$APP/Contents/MacOS/$APP_NAME"
cp "$ROOT/Widget/Info.plist" "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

echo "==> Ad-hoc code signing"
codesign --force --sign - --timestamp=none "$APP"
codesign --verify --verbose=1 "$APP" >/dev/null 2>&1 && echo "    signature verified"

echo
echo "Built: $APP"
echo "Run:   open \"$APP\""
