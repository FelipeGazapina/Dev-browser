#!/usr/bin/env sh
set -eu

cargo_bin="${CARGO_BIN:-$(command -v cargo || true)}"
if [ -z "$cargo_bin" ]; then
  echo "error: cargo not found. Install Rust from https://rustup.rs, then run this script again." >&2
  exit 1
fi
app_name="DevBrowserPoC"
bundle_root="target/cef-bundle"
app_path="$bundle_root/$app_name.app"
contents_path="$app_path/Contents"
macos_path="$contents_path/MacOS"
frameworks_path="$contents_path/Frameworks"
resources_path="$contents_path/Resources"
main_bin="target/debug/devbrowser-app"
helper_bin="target/debug/devbrowser-helper"

"$cargo_bin" build -p devbrowser-app --features cef-spike --bin devbrowser-app --bin devbrowser-helper

cef_dir="$(find target/debug/build -type d -name cef_macos_aarch64 | head -n 1)"
if [ -z "$cef_dir" ]; then
  echo "Could not find downloaded CEF directory under target/debug/build" >&2
  exit 1
fi

rm -rf "$app_path"
mkdir -p "$macos_path" "$frameworks_path" "$resources_path"

cp "$main_bin" "$macos_path/$app_name"
cp -R "$cef_dir/Chromium Embedded Framework.framework" "$frameworks_path/"

cat > "$contents_path/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>$app_name</string>
  <key>CFBundleDisplayName</key>
  <string>$app_name</string>
  <key>CFBundleIdentifier</key>
  <string>dev.local.devbrowser.poc</string>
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
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
  <key>NSCameraUsageDescription</key>
  <string>DevBrowserPoC</string>
  <key>NSMicrophoneUsageDescription</key>
  <string>DevBrowserPoC</string>
</dict>
</plist>
PLIST

for helper in "Helper" "Helper (GPU)" "Helper (Renderer)" "Helper (Plugin)" "Helper (Alerts)"; do
  helper_app="$frameworks_path/$app_name $helper.app"
  helper_contents="$helper_app/Contents"
  helper_macos="$helper_contents/MacOS"
  mkdir -p "$helper_macos" "$helper_contents/Resources" "$helper_contents/Frameworks"
  cp "$helper_bin" "$helper_macos/$app_name $helper"
  cat > "$helper_contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>$app_name $helper</string>
  <key>CFBundleDisplayName</key>
  <string>$app_name $helper</string>
  <key>CFBundleIdentifier</key>
  <string>dev.local.devbrowser.poc.$helper</string>
  <key>CFBundleExecutable</key>
  <string>$app_name $helper</string>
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
  <key>LSUIElement</key>
  <string>1</string>
</dict>
</plist>
PLIST
done

echo "$app_path"
