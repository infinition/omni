#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
REPO_ROOT="$(cd "$ROOT_DIR/.." && pwd)"
APP_NAME="OmniStudio"
BUNDLE_ID="com.infinition.OmniStudio"
VERSION="${VERSION:-0.1.0}"
DIST_DIR="$ROOT_DIR/dist"
DIST_APP="$DIST_DIR/${APP_NAME}.app"
INSTALL_APP="/Applications/${APP_NAME}.app"

cd "$ROOT_DIR"

echo "Building OmniStudio release binary..."
swift build -c release
BIN_PATH="$(swift build -c release --show-bin-path)/${APP_NAME}"

mkdir -p "$REPO_ROOT/.github" "$DIST_DIR"
ICON_PNG="$REPO_ROOT/.github/omni.png"
if [ ! -f "$ICON_PNG" ] || [ "${REGENERATE_ICON:-0}" = "1" ]; then
    swift "$ROOT_DIR/scripts/generate_icon.swift" "$ICON_PNG"
fi

ICONSET_DIR="$DIST_DIR/AppIcon.iconset"
rm -rf "$ICONSET_DIR"
mkdir -p "$ICONSET_DIR"
for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$ICON_PNG" --out "$ICONSET_DIR/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$ICON_PNG" --out "$ICONSET_DIR/icon_${sz}x${sz}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET_DIR" -o "$DIST_DIR/AppIcon.icns"
rm -rf "$ICONSET_DIR"

echo "Packaging ${DIST_APP}..."
rm -rf "$DIST_APP"
mkdir -p "$DIST_APP/Contents/MacOS"
mkdir -p "$DIST_APP/Contents/Resources/locales"
mkdir -p "$DIST_APP/Contents/Resources/firmware"

cp "$BIN_PATH" "$DIST_APP/Contents/MacOS/${APP_NAME}"
cp "$REPO_ROOT/locales/"*.json "$DIST_APP/Contents/Resources/locales/"
if [ -f "$REPO_ROOT/firmware/prebuilt/omni_os_merged_esp32s3.bin" ]; then
    cp "$REPO_ROOT/firmware/prebuilt/omni_os_merged_esp32s3.bin" "$DIST_APP/Contents/Resources/firmware/"
fi
cp "$DIST_DIR/AppIcon.icns" "$DIST_APP/Contents/Resources/AppIcon.icns"

cat > "$DIST_APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Omni Studio</string>
    <key>CFBundleExecutable</key>
    <string>${APP_NAME}</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Omni Studio</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
EOF

codesign --force --deep --sign - --identifier "$BUNDLE_ID" "$DIST_APP"

for arg in "$@"; do
    case "$arg" in
        --install)
            rm -rf "$INSTALL_APP"
            cp -R "$DIST_APP" "$INSTALL_APP"
            echo "Installed to ${INSTALL_APP}"
            ;;
        --dmg)
            DMG_PATH="$DIST_DIR/${APP_NAME}-${VERSION}-macos-arm64.dmg"
            ZIP_PATH="$DIST_DIR/${APP_NAME}-${VERSION}-macos-arm64.zip"
            SUM_PATH="$DIST_DIR/checksums-sha256.txt"
            rm -f "$DMG_PATH" "$ZIP_PATH" "$SUM_PATH"
            hdiutil create -volname "Omni Studio" -srcfolder "$DIST_APP" -ov -format UDZO "$DMG_PATH" >/dev/null
            ditto -c -k --sequesterRsrc --keepParent "$DIST_APP" "$ZIP_PATH"
            (cd "$DIST_DIR" && shasum -a 256 "$(basename "$DMG_PATH")" "$(basename "$ZIP_PATH")" > "$(basename "$SUM_PATH")")
            echo "Created DMG: $DMG_PATH"
            echo "Created ZIP: $ZIP_PATH"
            echo "Created checksums: $SUM_PATH"
            ;;
    esac
done

echo "Done: ${DIST_APP}"
