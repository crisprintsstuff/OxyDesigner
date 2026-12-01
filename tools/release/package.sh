#!/usr/bin/env bash
# Pack a release of the editor.
#
#   tools/release/package.sh <linux|macos|windows> <version> <bin-dir> <out-dir>
#
# version  tag-shaped, e.g. v0.0.1-alpha (the leading v is kept in file names)
# bin-dir  oxydesigner[.exe]
# out-dir  receives the archives (created if needed)
#
# Linux: a .tar.gz and an AppImage.
# macOS: a universal .app inside a .dmg (sign-macos.sh ad-hoc signs unless
#        Developer ID secrets are set).
# Windows: a portable .zip and an Inno Setup per-user installer.
#
# Adapted from OxyCharacter's tools/release/package.sh. OxyDesigner has no
# data bundle to ship: the UI font is embedded in the binary.
set -euo pipefail

PLATFORM="${1:?platform: linux, macos or windows}"
VERSION="${2:?version, e.g. v0.0.1-alpha}"
BIN_DIR="${3:?directory containing the binary}"
OUT_DIR="${4:?output directory}"

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SHORT="${VERSION#v}"
mkdir -p "$OUT_DIR"

case "$PLATFORM" in
  windows) EXE=".exe" ;;
  linux | macos) EXE="" ;;
  *)
    echo "unknown platform: $PLATFORM" >&2
    exit 1
    ;;
esac

SRC_EDITOR="$BIN_DIR/oxydesigner$EXE"
if [[ ! -f "$SRC_EDITOR" ]]; then
  echo "missing $SRC_EDITOR" >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
cp "$SRC_EDITOR" "$WORK/oxydesigner$EXE"
if [[ "$PLATFORM" != "windows" ]] && command -v strip >/dev/null 2>&1; then
  strip "$WORK/oxydesigner$EXE" || echo "strip failed; shipping an unstripped binary"
fi

# Licences and notes shipped with every package. Roboto is embedded in the
# binary, so its licence travels with it.
copy_shared() {
  local dest="$1"
  mkdir -p "$dest"
  cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$dest/"
  cp "$ROOT/assets/PROVENANCE.md" "$dest/PROVENANCE.md"
  cp "$ROOT/assets/fonts/LICENSE-ROBOTO" "$dest/LICENSE-ROBOTO"
  cp "$ROOT/tools/release/INSTALL.txt" "$dest/INSTALL.txt"
}

copy_flat() {
  local dest="$1"
  mkdir -p "$dest"
  cp "$WORK/oxydesigner$EXE" "$dest/oxydesigner$EXE"
  if [[ "$PLATFORM" != "windows" ]]; then
    chmod +x "$dest/oxydesigner$EXE"
  fi
  copy_shared "$dest"
}

package_linux() {
  local name stage
  name="OxyDesigner-${VERSION}-linux-x86_64"
  stage="$(mktemp -d)"
  copy_flat "$stage/$name"
  tar -C "$stage" -czf "$OUT_DIR/${name}.tar.gz" "$name"
  rm -rf "$stage"
  package_appimage "$name"
}

package_appimage() {
  local name="$1"
  local tools appdir linuxdeploy appimagetool
  tools="$(mktemp -d)"
  appdir="$(mktemp -d)/AppDir"
  # Use installed tools when present (LINUXDEPLOY / APPIMAGETOOL, or on
  # PATH, e.g. a dev container); otherwise download the continuous builds.
  linuxdeploy="${LINUXDEPLOY:-$(command -v linuxdeploy || true)}"
  appimagetool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
  if [[ -z "$linuxdeploy" || -z "$appimagetool" ]]; then
    echo "Downloading linuxdeploy and appimagetool"
    curl -fsSL -o "$tools/linuxdeploy.AppImage" \
      https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage
    curl -fsSL -o "$tools/appimagetool.AppImage" \
      https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod +x "$tools/linuxdeploy.AppImage" "$tools/appimagetool.AppImage"
    (
      cd "$tools"
      sha256sum linuxdeploy.AppImage appimagetool.AppImage
    )
    linuxdeploy="$tools/linuxdeploy.AppImage"
    appimagetool="$tools/appimagetool.AppImage"
  else
    echo "Using installed $linuxdeploy and $appimagetool"
  fi
  export APPIMAGE_EXTRACT_AND_RUN=1
  export ARCH=x86_64
  export LDAI_NO_APPSTREAM=1
  export NO_APPSTREAM=1
  "$linuxdeploy" --appdir "$appdir" \
    --executable "$WORK/oxydesigner" \
    --desktop-file "$ROOT/tools/release/oxydesigner.desktop" \
    --icon-file "$ROOT/tools/release/oxydesigner.png"
  mkdir -p "$appdir/usr/bin" "$appdir/usr/share/oxydesigner"
  # linuxdeploy's AppRun is often a symlink to the editor. Writing the script
  # through that link would replace the binary (OxyCharacter hit this).
  rm -f "$appdir/usr/bin/oxydesigner" "$appdir/AppRun"
  cp -a "$WORK/oxydesigner" "$appdir/usr/bin/oxydesigner"
  chmod +x "$appdir/usr/bin/oxydesigner"
  copy_shared "$appdir/usr/share/oxydesigner"
  cat > "$appdir/AppRun" << 'APPRUN'
#!/bin/sh
set -e
if [ -n "${APPDIR:-}" ]; then
  HERE="$APPDIR"
else
  HERE="$(CDPATH= cd -- "$(dirname "$0")" && pwd)"
fi
lib_path="${HERE}/usr/lib"
if [ -d "${HERE}/usr/lib/x86_64-linux-gnu" ]; then
  lib_path="${lib_path}:${HERE}/usr/lib/x86_64-linux-gnu"
fi
if [ -n "${LD_LIBRARY_PATH:-}" ]; then
  export LD_LIBRARY_PATH="${lib_path}:${LD_LIBRARY_PATH}"
else
  export LD_LIBRARY_PATH="${lib_path}"
fi
exec "${HERE}/usr/bin/oxydesigner" "$@"
APPRUN
  # winit and wgpu load these with dlopen. linuxdeploy only follows
  # DT_NEEDED, so without this the AppImage has no X11 or Vulkan loader.
  mkdir -p "$appdir/usr/lib"
  bundle_soname() {
    local soname="$1" path real base dep dep_path dep_real dep_base
    path="$(ldconfig -p 2>/dev/null | awk -v n="$soname" '$1==n { print $NF; exit }')"
    if [[ -z "$path" || ! -e "$path" ]]; then
      echo "warning: host library $soname was not found; the AppImage may not open a window"
      return 0
    fi
    real="$(readlink -f "$path")"
    base="$(basename "$real")"
    cp -a "$real" "$appdir/usr/lib/$base"
    if [[ "$base" != "$soname" ]]; then
      ln -sfn "$base" "$appdir/usr/lib/$soname"
    fi
    while read -r dep dep_path; do
      case "$dep" in
        linux-vdso.so* | ld-linux* | libc.so* | libm.so* | libdl.so* | libpthread.so* | librt.so* | libresolv.so* | libutil.so*)
          continue
          ;;
      esac
      [[ -n "${dep_path:-}" && -e "$dep_path" ]] || continue
      dep_real="$(readlink -f "$dep_path")"
      dep_base="$(basename "$dep_real")"
      if [[ ! -e "$appdir/usr/lib/$dep_base" ]]; then
        cp -a "$dep_real" "$appdir/usr/lib/$dep_base"
      fi
      if [[ "$dep_base" != "$dep" && ! -e "$appdir/usr/lib/$dep" ]]; then
        ln -sfn "$dep_base" "$appdir/usr/lib/$dep"
      fi
    done < <(ldd "$real" | awk '/=> \// { print $1, $3 }')
  }
  local soname
  for soname in \
    libxkbcommon.so.0 libxkbcommon-x11.so.0 \
    libX11.so.6 libX11-xcb.so.1 libxcb.so.1 libXcursor.so.1 libXrandr.so.2 libXi.so.6 \
    libXext.so.6 libXrender.so.1 libXfixes.so.3 libXinerama.so.1 \
    libwayland-client.so.0 libwayland-cursor.so.0 libwayland-egl.so.1 \
    libvulkan.so.1; do
    bundle_soname "$soname"
  done
  chmod +x "$appdir/AppRun"
  local out
  out="$OUT_DIR/${name}.AppImage"
  "$appimagetool" "$appdir" "$out"
  chmod +x "$out"
  rm -rf "$tools" "$(dirname "$appdir")"
}

package_macos() {
  local app dmg_src dmg attempt iconset
  app="$WORK/OxyDesigner.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$WORK/oxydesigner" "$app/Contents/MacOS/oxydesigner"
  chmod +x "$app/Contents/MacOS/oxydesigner"
  copy_shared "$app/Contents/Resources"
  # App icon from the generated PNG.
  iconset="$(mktemp -d)/OxyDesigner.iconset"
  mkdir -p "$iconset"
  for size in 16 32 128 256; do
    sips -z "$size" "$size" "$ROOT/tools/release/oxydesigner.png" \
      --out "$iconset/icon_${size}x${size}.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/OxyDesigner.icns"
  rm -rf "$(dirname "$iconset")"
  sed "s/VERSION_PLACEHOLDER/${SHORT}/g" "$ROOT/tools/release/Info.plist" > "$app/Contents/Info.plist"
  "$ROOT/tools/release/sign-macos.sh" app "$app"
  dmg_src="$(mktemp -d)"
  cp -R "$app" "$dmg_src/OxyDesigner.app"
  ln -s /Applications "$dmg_src/Applications"
  dmg="$OUT_DIR/OxyDesigner-${VERSION}-macos-universal.dmg"
  rm -f "$dmg"
  # "Resource busy" is a flake when a volume of this name is still attached.
  for attempt in 1 2 3 4 5; do
    if [[ -d /Volumes/OxyDesigner ]]; then
      hdiutil detach /Volumes/OxyDesigner >/dev/null 2>&1 \
        || hdiutil detach -force /Volumes/OxyDesigner >/dev/null 2>&1 \
        || true
    fi
    if hdiutil create -volname "OxyDesigner" -srcfolder "$dmg_src" -ov -format UDZO "$dmg"; then
      break
    fi
    if [[ "$attempt" -eq 5 ]]; then
      echo "hdiutil create failed after ${attempt} attempts" >&2
      exit 1
    fi
    echo "hdiutil create failed (attempt ${attempt}); retrying"
    sleep $((attempt * 3))
  done
  rm -rf "$dmg_src"
  "$ROOT/tools/release/sign-macos.sh" notarize "$dmg"
}

package_windows() {
  local name stage stage_win out_win iss_win archive_win
  name="OxyDesigner-${VERSION}-windows-x86_64"
  stage="$(mktemp -d)"
  copy_flat "$stage/$name"
  # Git for Windows can put GNU tar on PATH, which writes a TAR for .zip.
  archive_win="$(cygpath -w "$(cd "$OUT_DIR" && pwd)/${name}.zip")"
  (cd "$stage" && python -m zipfile -c "$archive_win" "$name")
  rm -rf "$stage"

  stage="$(mktemp -d)"
  copy_flat "$stage"
  # ISCC resolves a relative OutputDir against the script, so make it absolute.
  stage_win="$(cygpath -w "$stage")"
  out_win="$(cygpath -w "$(cd "$OUT_DIR" && pwd)")"
  iss_win="$(cygpath -w "$ROOT/tools/release/oxydesigner.iss")"
  OXY_ISS_VERSION="$SHORT" \
    OXY_ISS_SOURCE="$stage_win" \
    OXY_ISS_OUT="$out_win" \
    OXY_ISS_SCRIPT="$iss_win" \
    powershell.exe -NoProfile -File "$(cygpath -w "$ROOT/tools/release/innosetup.ps1")"
  rm -rf "$stage"
  local setup="$OUT_DIR/OxyDesigner-v${SHORT}-windows-x86_64-setup.exe"
  if [[ ! -f "$setup" ]]; then
    echo "installer was not written to $setup" >&2
    exit 1
  fi
}

case "$PLATFORM" in
  linux) package_linux ;;
  macos) package_macos ;;
  windows) package_windows ;;
esac

echo "Packages in $OUT_DIR:"
ls -lh "$OUT_DIR"
