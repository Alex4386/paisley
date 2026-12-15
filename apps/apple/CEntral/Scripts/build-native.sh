#!/bin/sh
# Xcode pre-build phase: builds CEntral's native library (apps/apple/CEntral/Native: the wince emulator from
# wince/ffi plus WebAssembly plugins and archive extraction) as a static library for every architecture of the current
# build, and puts one (fat) libcentral_native.a in $TARGET_TEMP_DIR/native, which LIBRARY_SEARCH_PATHS points at.
# Needs rustup with the Apple targets:
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
set -eu

# Xcode runs scripts with a minimal PATH; add the usual rustup locations.
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:/opt/homebrew/opt/rustup/bin:/usr/local/opt/rustup/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

NATIVE_DIR="$(cd "${SRCROOT}/Native" && pwd)"
# Share wince's target directory: the emulator crates are then built once for the app and the web/runner builds.
TARGET_DIR="$(cd "${SRCROOT}/../../../wince" && pwd)/target"
OUT_DIR="${TARGET_TEMP_DIR}/native"
mkdir -p "$OUT_DIR"

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found. Install Rust (https://rustup.rs) and the Apple targets listed in $0." >&2
  exit 1
fi

triple_for() {
  case "$PLATFORM_NAME/$1" in
    macosx/arm64) echo aarch64-apple-darwin ;;
    macosx/x86_64) echo x86_64-apple-darwin ;;
    iphoneos/arm64) echo aarch64-apple-ios ;;
    iphonesimulator/arm64) echo aarch64-apple-ios-sim ;;
    iphonesimulator/x86_64) echo x86_64-apple-ios ;;
    *) echo "error: unsupported platform/arch $PLATFORM_NAME/$1" >&2; return 1 ;;
  esac
}

LIBS=""
for ARCH in $ARCHS; do
  TRIPLE="$(triple_for "$ARCH")"
  echo "central-native: cargo build --release --target $TRIPLE"
  # SDKROOT from Xcode names the target SDK; cargo also links host build scripts, which must not use it.
  env -u SDKROOT CARGO_TARGET_DIR="$TARGET_DIR" cargo build --release --lib \
    --manifest-path "$NATIVE_DIR/Cargo.toml" --target "$TRIPLE"
  LIBS="$LIBS $TARGET_DIR/$TRIPLE/release/libcentral_native.a"
done

# shellcheck disable=SC2086
lipo -create $LIBS -output "$OUT_DIR/libcentral_native.a.tmp"
mv -f "$OUT_DIR/libcentral_native.a.tmp" "$OUT_DIR/libcentral_native.a"
