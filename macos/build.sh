#!/bin/sh
# Builds build/DhivehiSpeller.service (universal: arm64 + x86_64), ad-hoc signed.
# Needs: Xcode Command Line Tools (swiftc), rustup.
set -eu
cd "$(dirname "$0")"
OUT=build/DhivehiSpeller.service
MIN=13.0

for t in aarch64-apple-darwin x86_64-apple-darwin; do
  MACOSX_DEPLOYMENT_TARGET=$MIN cargo build --release --manifest-path dvspell-ffi/Cargo.toml --target "$t"
done

rm -rf build && mkdir -p "$OUT/Contents/MacOS"
for a in arm64:aarch64 x86_64:x86_64; do
  arch=${a%%:*}; rt=${a##*:}
  swiftc -O -module-name DhivehiSpeller -target "$arch-apple-macos$MIN" \
    -import-objc-header SpellServer/dvspell.h SpellServer/main.swift \
    "dvspell-ffi/target/$rt-apple-darwin/release/libdvspell_ffi.a" \
    -o "build/DhivehiSpeller-$arch"
done
lipo -create build/DhivehiSpeller-arm64 build/DhivehiSpeller-x86_64 -output "$OUT/Contents/MacOS/DhivehiSpeller"
rm build/DhivehiSpeller-arm64 build/DhivehiSpeller-x86_64
cp SpellServer/Info.plist "$OUT/Contents/Info.plist"

# Ad-hoc signature for local testing. A release signs with Developer ID
# (codesign --options runtime --timestamp) and is notarized.
codesign --force --sign - "$OUT"
echo "built $OUT"
