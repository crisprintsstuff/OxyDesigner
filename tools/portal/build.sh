#!/usr/bin/env bash
# From the repository root, with Rust targets installed and Python >=3.11.
set -euo pipefail
target=$1
triple=$2
extra=${3:-}
manifest=tools/portal/Cargo.toml
portal=https://github.com/crisprintsstuff/OxyPortal
rev=$(sed -n 's/^portal-wire = .*rev = "\([^"]*\)".*/\1/p' "$manifest")
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
if [[ ${GITHUB_EVENT_NAME:-} == release ]]; then
    test "$GITHUB_REF_NAME" = "v$version"
    test -f "docs/release-notes/v$version.md"
fi
export CARGO_TARGET_DIR="$PWD/target"
# Seed the isolated workspace from the desktop dependency set.
cp Cargo.lock tools/portal/Cargo.lock
cargo metadata --manifest-path "$manifest" --format-version 1 > /dev/null
cargo install --locked --git "$portal" --rev "$rev" portalapp
build() {
    cargo build --locked --manifest-path "$manifest" --release --target "$1" --bin oxydesigner-worker
}
build "$triple"
worker="target/$triple/release/oxydesigner-worker"
case "$target" in
    windows-x86_64) worker="$worker.exe" ;;
    macos-universal)
        build "$extra"
        lipo -create "$worker" "target/$extra/release/oxydesigner-worker" -output target/universal
        worker=target/universal
        codesign --force --sign - --timestamp=none "$worker"
        ;;
esac
python tools/portal/release.py pack "$version" "$target" "$worker"
if [[ "$target" == linux-x86_64 ]]; then
    export WGPU_BACKEND=vulkan
    cargo test --locked --manifest-path "$manifest" --release --target "$triple" \
        --bin oxydesigner-worker portal_tests
    test "$(git -C target/portal-alpha rev-parse HEAD)" = "$rev"
    grep -Fx 'version = "0.0.1-alpha.1"' target/portal-alpha/Cargo.toml
    cargo build --locked --manifest-path "$manifest" --target "$triple" \
        --release --features alpha-test --example alpha
    timeout 90 "target/$triple/release/examples/alpha" "dist/oxydesigner-$version-$target.portalapp"
fi
