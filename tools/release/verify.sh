#!/usr/bin/env bash
# Check a just-built release directory. Used by .github/workflows/release.yml.
#
#   tools/release/verify.sh <linux|macos|windows> <out-dir>
#
# Every platform runs `oxydesigner --version` from the package (it prints and
# exits without opening a window). Linux also opens the editor under Xvfb
# with a software Vulkan driver and checks a screenshot is written.
set -euo pipefail

PLATFORM="${1:?platform}"
OUT="${2:?output directory}"

fail() {
  echo "verify: $*" >&2
  exit 1
}

abs_path() {
  local f="$1"
  echo "$(cd "$(dirname "$f")" && pwd)/$(basename "$f")"
}

require_listing() {
  local listing="$1"
  shift
  local needle
  for needle in "$@"; do
    if ! grep -q "$needle" <<<"$listing"; then
      echo "$listing" >&2
      fail "archive is missing $needle"
    fi
  done
}

check_version() {
  local bin="$1" out
  out="$("$bin" --version)"
  echo "$out"
  grep -q "^OxyDesigner " <<<"$out" || fail "$bin --version printed: $out"
}

case "$PLATFORM" in
  linux)
    tarball="$(abs_path "$(echo "$OUT"/OxyDesigner-*-linux-x86_64.tar.gz)")"
    appimage="$(abs_path "$(echo "$OUT"/OxyDesigner-*-linux-x86_64.AppImage)")"
    [[ -f "$tarball" && -f "$appimage" ]] || fail "expected a tar.gz and an AppImage in $OUT"
    listing="$(tar -tzf "$tarball")"
    require_listing "$listing" '/oxydesigner$' '/LICENSE-MIT$' '/LICENSE-APACHE$' \
      '/LICENSE-ROBOTO$' '/PROVENANCE.md$' '/INSTALL.txt$'
    extracted="$(mktemp -d)"
    tar -xzf "$tarball" -C "$extracted"
    root="$(echo "$extracted"/OxyDesigner-*)"
    # The runner's own glibc proves nothing about older systems: check the
    # symbol versions the binary needs.
    max_glibc="${OXY_MAX_GLIBC:-2.39}"
    need="$(objdump -T "$root/oxydesigner" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
    [[ -n "$need" ]] || fail "could not read the glibc version oxydesigner needs"
    echo "oxydesigner needs glibc $need (limit $max_glibc)"
    [[ "$(printf '%s\n%s\n' "$need" "$max_glibc" | sort -V | tail -n 1)" == "$max_glibc" ]] \
      || fail "oxydesigner needs glibc $need, newer than the supported $max_glibc"
    check_version "$root/oxydesigner"
    chmod +x "$appimage"
    export APPIMAGE_EXTRACT_AND_RUN=1
    check_version "$appimage"
    if command -v xvfb-run >/dev/null 2>&1 || command -v Xvfb >/dev/null 2>&1; then
      export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}"
      unset WAYLAND_DISPLAY
      smoke_editor() {
        local bin="$1" shot="$2"
        rm -f "$shot"
        if command -v xvfb-run >/dev/null 2>&1; then
          xvfb-run -a -s "-screen 0 1440x900x24" \
            "$bin" --workspace simulate --simulate --frames 60 --screenshot "$shot"
        else
          local display=":98" xvfb_pid
          Xvfb "$display" -screen 0 1440x900x24 >/tmp/oxy-xvfb.log 2>&1 &
          xvfb_pid=$!
          sleep 1
          DISPLAY="$display" "$bin" --workspace simulate --simulate --frames 60 --screenshot "$shot"
          kill "$xvfb_pid" >/dev/null 2>&1 || true
        fi
        [[ -s "$shot" ]] || fail "editor smoke screenshot was not written ($shot)"
        echo "editor smoke screenshot: $shot"
      }
      smoke_editor "$root/oxydesigner" "${OXY_SMOKE_SHOT:-/tmp/oxy-release-smoke.png}"
      smoke_editor "$appimage" /tmp/oxy-appimage-smoke.png
    fi
    ;;
  macos)
    dmg="$(abs_path "$(echo "$OUT"/OxyDesigner-*-macos-universal.dmg)")"
    [[ -f "$dmg" ]] || fail "expected a dmg in $OUT"
    mnt="$(mktemp -d)"
    hdiutil attach -nobrowse -readonly -mountpoint "$mnt" "$dmg"
    trap 'hdiutil detach "$mnt" >/dev/null 2>&1 || hdiutil detach -force "$mnt" >/dev/null 2>&1 || true' EXIT
    app="$mnt/OxyDesigner.app"
    [[ -x "$app/Contents/MacOS/oxydesigner" ]] || fail "editor missing from the app bundle"
    for f in LICENSE-MIT LICENSE-APACHE LICENSE-ROBOTO PROVENANCE.md INSTALL.txt OxyDesigner.icns; do
      [[ -f "$app/Contents/Resources/$f" ]] || fail "$f missing from Resources"
    done
    info="$(lipo -info "$app/Contents/MacOS/oxydesigner")"
    echo "$info"
    grep -q "x86_64" <<<"$info" || fail "no x86_64 slice"
    grep -q "arm64" <<<"$info" || fail "no arm64 slice"
    check_version "$app/Contents/MacOS/oxydesigner"
    ;;
  windows)
    zip="$(abs_path "$(echo "$OUT"/OxyDesigner-*-windows-x86_64.zip)")"
    setup="$(abs_path "$(echo "$OUT"/OxyDesigner-*-windows-x86_64-setup.exe)")"
    [[ -f "$zip" && -f "$setup" ]] || fail "expected a zip and a setup exe in $OUT"
    zip_win="$(cygpath -w "$zip")"
    listing="$(python -c '
import sys
from zipfile import ZipFile
with ZipFile(sys.argv[1]) as archive:
    bad = archive.testzip()
    if bad is not None:
        sys.exit(f"Corrupt ZIP entry: {bad}")
    print("\n".join(archive.namelist()))
' "$zip_win")"
    require_listing "$listing" '/oxydesigner.exe$' '/LICENSE-MIT$' '/LICENSE-APACHE$' \
      '/LICENSE-ROBOTO$' '/PROVENANCE.md$' '/INSTALL.txt$'
    size="$(wc -c < "$setup")"
    if [[ "$size" -lt 2000000 ]]; then
      fail "installer is only $size bytes"
    fi
    extracted="$(mktemp -d)"
    python -m zipfile -e "$zip_win" "$(cygpath -w "$extracted")"
    root="$(echo "$extracted"/OxyDesigner-*)"
    check_version "$root/oxydesigner.exe"

    # Silent per-user install with the optional desktop shortcut enabled.
    dest="$(mktemp -d)"
    dest_win="$(cygpath -w "$dest")"
    log_win="$(cygpath -w /tmp/oxy-setup.log)"
    MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' \
      "$setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART "/DIR=$dest_win" "/LOG=$log_win" /TASKS=desktopicon
    desktop_win="$(powershell.exe -NoProfile -Command '[Environment]::GetFolderPath("DesktopDirectory")' | tr -d '\r')"
    desktop="$(cygpath -u "$desktop_win")"
    [[ -f "$desktop/OxyDesigner.lnk" ]] || fail "installer did not create its desktop shortcut"
    [[ -f "$dest/oxydesigner.exe" && -f "$dest/LICENSE-ROBOTO" ]] \
      || fail "installer did not lay down the editor and licences"
    check_version "$dest/oxydesigner.exe"
    start_menu="$(cygpath "$APPDATA")/Microsoft/Windows/Start Menu/Programs/OxyDesigner"
    [[ -f "$start_menu/OxyDesigner.lnk" ]] || fail "Start Menu shortcut was not created ($start_menu)"
    [[ -f "$start_menu/Uninstall OxyDesigner.lnk" ]] || fail "uninstall shortcut was not created"
    uninstaller="$(echo "$dest"/unins*.exe)"
    [[ -f "$uninstaller" ]] || fail "uninstaller was not written"
    MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*' \
      "$uninstaller" /VERYSILENT /NORESTART
    [[ ! -f "$dest/oxydesigner.exe" ]] || fail "uninstaller left the editor in place"
    ;;
  *)
    fail "unknown platform $PLATFORM"
    ;;
esac

echo "verify: $PLATFORM packages ok"
