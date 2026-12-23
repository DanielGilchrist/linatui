#!/usr/bin/env bash
# Builds one published binary into dist/ and checks it says what it is.
#
#   build.sh <stable|nightly> <target> <name>
set -euo pipefail
channel="$1" target="$2" name="$3"

commit="$(git rev-parse --short=7 HEAD)"
case "$channel" in
  stable)
    export LINATUI_BUILD_STABLE=1
    expected="linatui $(cargo pkgid | sed 's/.*[#@]//')"
    ;;
  nightly)
    LINATUI_BUILD_NIGHTLY="$(date -u +%F)"
    export LINATUI_BUILD_NIGHTLY LINATUI_BUILD_COMMIT="$commit"
    expected="linatui nightly ($commit $LINATUI_BUILD_NIGHTLY)"
    ;;
  *) echo "no channel called $channel" >&2; exit 2 ;;
esac

cargo build --release --locked --target "$target"
built="${CARGO_TARGET_DIR:-target}/$target/release/linatui"

said="$("$built" --version)"
if [ "$said" != "$expected" ]; then
  echo "$name says '$said', not '$expected'" >&2
  exit 1
fi
mkdir -p dist
cp "$built" "dist/$name"
echo "$name: $said"
