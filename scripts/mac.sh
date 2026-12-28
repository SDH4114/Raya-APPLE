#!/bin/bash
# Builds Raya.app for Apple silicon: scripts/mac.sh. The result is dist/Raya.app and a zip of it.
# SIGN names a certificate. Without one the app is signed for this computer only, and macOS would know it by its exact bytes and ask
# for its permissions again after every build. So it's told to go by the name instead.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=stable MACOSX_DEPLOYMENT_TARGET=13.0
# - Where this computer keeps its files is nobody's business: messages about failures would carry its paths.
# - ggml asks at run time how new macOS is, and the answer is in a library of clang's that Rust leaves out.
export RUSTFLAGS="--remap-path-prefix=$HOME=~ -C link-arg=$(xcrun clang --print-file-name=libclang_rt.osx.a)"
export CFLAGS="-ffile-prefix-map=$HOME=~" CXXFLAGS="-ffile-prefix-map=$HOME=~"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cargo build --release -p raya

app=dist/Raya.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/raya "$app/Contents/MacOS/raya"
cp crates/app/icons/raya.icns LICENSE "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.sdh4114.raya</string>
<key>CFBundleName</key><string>Raya</string>
<key>CFBundleExecutable</key><string>raya</string>
<key>CFBundleIconFile</key><string>raya</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>CFBundleLocalizations</key><array><string>en</string><string>ru</string><string>uk</string><string>az</string><string>tr</string><string>de</string><string>fr</string><string>es</string><string>pt</string><string>it</string></array>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Raya listens while you hold her shortcut. Sound never leaves this Mac.</string>
</dict></plist>
PLIST
requirement=()
[[ -n "${SIGN:-}" ]] || requirement=(-r='designated => identifier "com.sdh4114.raya"')
codesign --force --sign "${SIGN:--}" --identifier com.sdh4114.raya ${requirement[@]+"${requirement[@]}"} "$app"
codesign --verify --strict "$app"
ditto -c -k --norsrc --noextattr --keepParent "$app" "dist/Raya-$version-mac.zip"
ls -lh "dist/Raya-$version-mac.zip"
