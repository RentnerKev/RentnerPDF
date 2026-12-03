#!/usr/bin/env bash
set -Eeuo pipefail

version=0.2.130
sha256=9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f
archive="wasm-bindgen-${version}-x86_64-unknown-linux-musl"
bash "$(dirname "${BASH_SOURCE[0]}")/install-release-binary.sh" \
    "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$archive.tar.gz" \
    "$sha256" "$archive/wasm-bindgen" "$RUNNER_TEMP/wasm-bindgen"
