#!/bin/sh
# Builds target/release/Summit.app, with its name and icon in the Dock.
# With UNIVERSAL set, it runs on both Apple silicon and Intel.
set -e
cd "$(dirname "$0")/.."
if [ -n "$UNIVERSAL" ]; then
    for target in aarch64-apple-darwin x86_64-apple-darwin; do
        cargo build --release --locked --target $target
    done
    mkdir -p target/release
    lipo -create -output target/release/summit target/*-apple-darwin/release/summit
else
    cargo build --release
fi

app=target/release/Summit.app/Contents
icons=target/Summit.iconset
version=$(sed -n 's/^version = "\([0-9.]*\).*/\1/p' Cargo.toml | head -1)
mkdir -p "$app/MacOS" "$app/Resources" "$icons"

for size in 16 32 128 256 512; do
    sips -z $size $size assets/icon.png --out "$icons/icon_${size}x$size.png" > /dev/null
    sips -z $((size * 2)) $((size * 2)) assets/icon.png --out "$icons/icon_${size}x$size@2x.png" > /dev/null
done
iconutil -c icns "$icons" -o "$app/Resources/Summit.icns"

cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Summit</string>
    <key>CFBundleIdentifier</key><string>io.github.aqu1tain.summit</string>
    <key>CFBundleExecutable</key><string>summit</string>
    <key>CFBundleIconFile</key><string>Summit</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
cp target/release/summit "$app/MacOS/summit.new"
mv "$app/MacOS/summit.new" "$app/MacOS/summit"
cp assets/loenn/LICENSE "$app/Resources/Loenn-LICENSE"
codesign --force --sign - target/release/Summit.app
echo "target/release/Summit.app"
