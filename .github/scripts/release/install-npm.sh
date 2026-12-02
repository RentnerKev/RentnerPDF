#!/usr/bin/env bash
set -Eeuo pipefail

version=11.18.0
sha512=4faecce0be70366d1c67b1012c4adc1246354a6cc45bf589f92003073b05518d547403df1475c542d67a4845e22b4fafcd7cac0af02c7a96cc6814f09eb003fb
directory="$(mktemp -d "$RUNNER_TEMP/rentnerpdf-npm.XXXXXX")"
archive="$directory/npm.tgz"
curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 \
    --output "$archive" "https://registry.npmjs.org/npm/-/npm-$version.tgz"
printf '%s  %s\n' "$sha512" "$archive" | sha512sum --check --strict
tar --extract --gzip --force-local --file "$archive" --directory "$directory" --no-same-owner
npm_bin="$directory/bin"
mkdir -- "$npm_bin"
ln -s -- ../package/bin/npm-cli.js "$npm_bin/npm"
test "$("$npm_bin/npm" --version)" = "$version"
printf '%s\n' "$npm_bin" >> "$GITHUB_PATH"
