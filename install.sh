#!/usr/bin/env sh
# Builds linatui and installs it to ~/.local/bin, replacing any previous build.
set -eu

cd "$(dirname "$0")"
commit="$(git rev-parse --short HEAD 2>/dev/null || true)"
if [ -n "$commit" ] && [ -n "$(git status --porcelain 2>/dev/null)" ]; then
  commit="$commit+changes"
fi
if [ -n "$commit" ]; then
  export LINATUI_BUILD_COMMIT="$commit"
fi
cargo build --release --locked

bin="$HOME/.local/bin"
mkdir -p "$bin"
fresh="$(mktemp "$bin/.linatui.XXXXXX")"
trap 'rm -f "$fresh"' EXIT
cp "${CARGO_TARGET_DIR:-target}/release/linatui" "$fresh"
chmod 755 "$fresh"
mv -f "$fresh" "$bin/linatui"
trap - EXIT
echo "installed $("$bin/linatui" --version) to $bin/linatui"
