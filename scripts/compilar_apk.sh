#!/usr/bin/env bash
# Builds the ClipBook APK.
#
# Requires: rustup with the Android targets, cargo-ndk, Android SDK + NDK and Java 17+.
#   rustup target add aarch64-linux-android x86_64-linux-android
#   cargo install cargo-ndk
#   export ANDROID_HOME=$HOME/Android/Sdk
#   export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/<version>
#
# Usage: scripts/compilar_apk.sh [debug|release]   (default: release)
set -euo pipefail
cd "$(dirname "$0")/.."

# Optional local setup (not in git): a script that exports ANDROID_HOME, ANDROID_NDK_HOME and PATH
AMBIENTE="${CLIPBOOK_AMBIENTE:-$PWD/scripts/ambiente.local.sh}"
# shellcheck disable=SC1090
[ -f "$AMBIENTE" ] && source "$AMBIENTE"
# Separate folder, so it does not mix with the desktop build
export CARGO_TARGET_DIR="$PWD/target/android"

PERFIL="${1:-release}"
JNI=android/app/src/main/jniLibs

: "${ANDROID_HOME:?set ANDROID_HOME (Android SDK folder)}"
command -v cargo-ndk >/dev/null || { echo "install cargo-ndk: cargo install cargo-ndk" >&2; exit 1; }

FLAG=""
[ "$PERFIL" = release ] && FLAG="--release"

# Keep local folder names out of the APK (the last matching prefix wins)
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup"
RUSTFLAGS="$RUSTFLAGS --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/clipbook"
export RUSTFLAGS

echo "==> Building libclipbook.so (arm64-v8a, x86_64)"
# --link-libcxx-shared: openh264 (video) is C++ and needs libc++_shared.so in the APK
cargo ndk -t arm64-v8a -t x86_64 -P 26 --link-libcxx-shared -o "$JNI" build -p clipbook_app --lib $FLAG

echo "==> Packaging the APK with Gradle"
cd android
[ -f local.properties ] || echo "sdk.dir=$ANDROID_HOME" > local.properties
if [ -x ./gradlew ]; then GRADLE=./gradlew; else GRADLE=gradle; fi
if [ "$PERFIL" = release ]; then
  $GRADLE assembleRelease
  APK=app/build/outputs/apk/release/app-release.apk
else
  $GRADLE assembleDebug
  APK=app/build/outputs/apk/debug/app-debug.apk
fi
cd ..
mkdir -p dist
cp "android/$APK" "dist/ClipBook-$PERFIL.apk"
echo "==> Done: dist/ClipBook-$PERFIL.apk"
