#!/bin/sh
# Build Subarashi Player.app for macOS — a real bundle with the icon,
# the kind you can drag into Applications.
#
#   sh packaging/make_macos_app.sh
#
# Leaves Subarashi Player.app in packaging/dist/.

set -e
cd "$(dirname "$0")/.."

cargo build --release

APP="packaging/dist/Subarashi Player.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp target/release/subarashi-player "$APP/Contents/MacOS/subarashi-player"
cp assets/branding/icon.icns "$APP/Contents/Resources/icon.icns"

# the extensions that come with the player, without what Python leaves behind
mkdir -p "$APP/Contents/Resources/extensions"
for folder in extensions/*/; do
	(cd extensions && tar -c --exclude '__pycache__' --exclude '.*' "$(basename "$folder")") | tar -x -C "$APP/Contents/Resources/extensions"
done

cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key>
	<string>Subarashi Player</string>
	<key>CFBundleDisplayName</key>
	<string>Subarashi Player</string>
	<key>CFBundleIdentifier</key>
	<string>com.subarashi.player</string>
	<key>CFBundleVersion</key>
	<string>0.1.0</string>
	<key>CFBundleShortVersionString</key>
	<string>0.1.0</string>
	<key>CFBundleExecutable</key>
	<string>subarashi-player</string>
	<key>CFBundleIconFile</key>
	<string>icon.icns</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>LSMinimumSystemVersion</key>
	<string>11.0</string>
</dict>
</plist>
PLIST

# signed as a whole, extensions included, though by nobody in particular
codesign --force --sign - "$APP"

echo "built $APP"
