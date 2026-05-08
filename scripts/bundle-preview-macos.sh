#!/usr/bin/env sh
set -eu

cargo_bin="${CARGO_BIN:-$(command -v cargo || true)}"
if [ -z "$cargo_bin" ]; then
  echo "error: cargo not found. Install Rust from https://rustup.rs, then run this script again." >&2
  exit 1
fi
app_name="DevBrowserPreview"
bundle_root="target/preview-bundle"
app_path="$bundle_root/$app_name.app"
contents_path="$app_path/Contents"
macos_path="$contents_path/MacOS"
resources_path="$contents_path/Resources"
main_bin="target/debug/devbrowser-preview"

"$cargo_bin" build -p devbrowser-app --bin devbrowser-preview

rm -rf "$app_path"
mkdir -p "$macos_path" "$resources_path"

cp "$main_bin" "$macos_path/$app_name"

cat > "$contents_path/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>$app_name</string>
  <key>CFBundleDisplayName</key>
  <string>DevBrowser Preview</string>
  <key>CFBundleIdentifier</key>
  <string>dev.local.devbrowser.preview</string>
  <key>CFBundleExecutable</key>
  <string>$app_name</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>0.1.0</string>
  <key>CFBundleVersion</key>
  <string>0.1.0</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSCameraUsageDescription</key>
  <string>DevBrowser Preview</string>
  <key>NSMicrophoneUsageDescription</key>
  <string>DevBrowser Preview</string>
</dict>
</plist>
PLIST

echo "$app_path"
