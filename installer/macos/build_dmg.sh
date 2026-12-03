#!/bin/bash
# 建置 macOS Universal 版 AwayZip.app 並做成 DMG。
#
#   installer/macos/build_dmg.sh            只建置、不簽章（自己用）
#   SIGN_ID="Developer ID Application: …" NOTARY_PROFILE=<notarytool 鑰匙圈設定檔> installer/macos/build_dmg.sh
#                                            簽章 + 公證 + staple（發佈用）
#
# 需要：rustup target add aarch64-apple-darwin x86_64-apple-darwin
# 公證設定檔先用 `xcrun notarytool store-credentials <名稱>` 建立，密碼不要寫進這裡。
set -euo pipefail
cd "$(dirname "$0")/../.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
OUT=dist/macos
APP="$OUT/AwayZip.app"
DMG="$OUT/AwayZip-$VERSION-macOS.dmg"

echo "== 建置 $VERSION"
cargo build --release --bin AwayZip --target aarch64-apple-darwin
cargo build --release --bin AwayZip --target x86_64-apple-darwin

rm -rf "$OUT"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/AwayZip" \
  target/aarch64-apple-darwin/release/AwayZip target/x86_64-apple-darwin/release/AwayZip
iconutil -c icns assets/AwayZip.iconset -o "$APP/Contents/Resources/AwayZip.icns"
cp LICENSE "$APP/Contents/Resources/LICENSE.txt"
cp THIRD-PARTY-NOTICES.txt "$APP/Contents/Resources/"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>AwayZip</string>
  <key>CFBundleDisplayName</key><string>AwayZip</string>
  <key>CFBundleIdentifier</key><string>cc.awaysu.awayzip</string>
  <key>CFBundleExecutable</key><string>AwayZip</string>
  <key>CFBundleIconFile</key><string>AwayZip</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright © 2026 Chih-Wei Su (Awaysu)</string>
</dict>
</plist>
EOF

if [ -n "${SIGN_ID:-}" ]; then
  echo "== 簽章 App"
  codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$APP"
  codesign --verify --strict --verbose=2 "$APP"
  if [ -n "${NOTARY_PROFILE:-}" ]; then
    echo "== 公證 App"
    ditto -c -k --keepParent "$APP" "$OUT/AwayZip-notarize.zip"
    xcrun notarytool submit "$OUT/AwayZip-notarize.zip" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$APP"
    rm -f "$OUT/AwayZip-notarize.zip"
  fi
fi

echo "== 製作 DMG"
STAGE="$OUT/dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "AwayZip $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
rm -rf "$STAGE"

if [ -n "${SIGN_ID:-}" ]; then
  codesign --force --timestamp --sign "$SIGN_ID" "$DMG"
  if [ -n "${NOTARY_PROFILE:-}" ]; then
    echo "== 公證 DMG"
    xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG"
    spctl -a -t open --context context:primary-signature -v "$DMG"
  fi
fi
echo "完成：$DMG"
