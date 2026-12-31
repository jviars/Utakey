#!/bin/sh
# Build Subarashi Player.app for macOS — a real bundle with the icon,
# the kind you can drag into Applications.
#
#   sh packaging/make_macos_app.sh
#
# Leaves Subarashi Player.app in packaging/dist/, and the same zipped to pass on.

set -e
cd "$(dirname "$0")/.."

# whoever gets it needn't know what your home folder is called
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=home" cargo build --release

APP="packaging/dist/Subarashi Player.app"
VERSION="$(sh packaging/version.sh)"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp target/release/subarashi-player "$APP/Contents/MacOS/subarashi-player"
# macOS 26 and later take the icon from Assets.car, light, dark or tinted; the
# app itself puts on the dark one where the Mac leaves that to it
cp assets/branding/icon.icns assets/branding/dark.icns assets/branding/mac/Assets.car "$APP/Contents/Resources/"

sh packaging/copy_extras.sh "$APP/Contents/Resources/extensions" "$APP/Contents/Resources/licences"
sh packaging/build_programs.sh "$APP/Contents/Resources/extensions"

cat > "$APP/Contents/Info.plist" <<PLIST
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
	<string>$VERSION</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleExecutable</key>
	<string>subarashi-player</string>
	<key>CFBundleIconFile</key>
	<string>icon.icns</string>
	<key>CFBundleIconName</key>
	<string>AppIcon</string>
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

ZIP="packaging/dist/Subarashi-Player-$VERSION-Mac.zip"
rm -f "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"

echo "built $APP and $ZIP"
