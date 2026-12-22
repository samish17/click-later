#!/bin/bash
# Double-click on a Mac to build "Click Later.app".
set -e
cd "$(dirname "$0")"
if ! xcode-select -p >/dev/null 2>&1; then
  xcode-select --install || true
  echo "Finish installing Apple's command line tools, then run this again."; exit 1
fi
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if ! command -v cargo >/dev/null; then
  echo "Rust is needed. Install it from https://rustup.rs, then run this again."; exit 1
fi
cargo build --release --locked
APP="Click Later.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/click-later "$APP/Contents/MacOS/click-later"
SET="$(mktemp -d)/icon.iconset"; mkdir "$SET"
for s in 16 32 128 256; do sips -z $s $s assets/icon.png --out "$SET/icon_${s}x${s}.png" >/dev/null; done
iconutil -c icns "$SET" -o "$APP/Contents/Resources/icon.icns"
cat > "$APP/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Click Later</string>
<key>CFBundleIdentifier</key><string>app.clicklater</string>
<key>CFBundleExecutable</key><string>click-later</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSAppNapIsDisabled</key><true/>
</dict></plist>
P
codesign --force --deep -s - "$APP"
echo "Done. Drag \"$APP\" into your Applications folder."
open -R "$APP"
