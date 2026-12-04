#!/usr/bin/env bash
set -euo pipefail

# Builds a Lynix AppImage that acts as an installer.
# Requirements: cargo, curl, linuxdeploy/appimagetool (downloaded automatically if missing).

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(grep '^version' Cargo.toml | head -n1 | sed 's/.*"\(.*\)"/\1/')"
APP_NAME="Lynix"
DIST_DIR="$ROOT_DIR/dist"
BUILD_DIR="$ROOT_DIR/target/appimage"
APPDIR="$BUILD_DIR/AppDir"

echo "==> Building lynix-gui (release)"
cargo build --release -p lynix-gui

echo "==> Preparing AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/scalable/apps" "$APPDIR/usr/share/applications"
cp "$ROOT_DIR/target/release/lynix-gui" "$APPDIR/usr/bin/lynix-gui"
chmod +x "$APPDIR/usr/bin/lynix-gui"
cp "$ROOT_DIR/assets/lynix.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/lynix.svg"
cp "$ROOT_DIR/packaging/appimage/lynix.desktop" "$APPDIR/usr/share/applications/lynix.desktop"
cp "$ROOT_DIR/packaging/appimage/AppRun" "$APPDIR/AppRun"
chmod +x "$APPDIR/AppRun"
# AppImage icon/desktop conventions (top-level)
cp "$ROOT_DIR/assets/lynix.svg" "$APPDIR/lynix.svg"
cp "$ROOT_DIR/packaging/appimage/lynix.desktop" "$APPDIR/lynix.desktop"

mkdir -p "$DIST_DIR"

APPIMAGETOOL="${APPIMAGETOOL:-$BUILD_DIR/appimagetool-x86_64.AppImage}"
if [ ! -x "$APPIMAGETOOL" ]; then
  echo "==> Downloading appimagetool"
  mkdir -p "$BUILD_DIR"
  curl -L -o "$APPIMAGETOOL" \
    "https://github.com/AppImage/appimagetool/releases/latest/download/appimagetool-x86_64.AppImage"
  chmod +x "$APPIMAGETOOL"
fi

OUT="$DIST_DIR/${APP_NAME}-${VERSION}-x86_64.AppImage"
echo "==> Packing $OUT"
# appimagetool may require FUSE on some systems; --appimage-extract-and-run fallback is handled by user env if needed.
ARCH=x86_64 "$APPIMAGETOOL" "$APPDIR" "$OUT"

echo "==> Done"
echo "$OUT"
