#!/usr/bin/env bash
set -Eeuo pipefail

url="$1"
sha256="$2"
member="$3"
destination="$4"
archive="$(mktemp "$RUNNER_TEMP/rentnerpdf-tool.XXXXXX")"
trap 'rm -f -- "$archive" "$archive.bin"' EXIT

curl --fail --silent --show-error --location --retry 3 \
    --proto '=https' --tlsv1.2 --output "$archive" "$url"
printf '%s  %s\n' "$sha256" "$archive" | sha256sum --check --strict
tar --extract --to-stdout --file="$archive" -- "$member" > "$archive.bin"
install -m 0755 "$archive.bin" "$destination"
