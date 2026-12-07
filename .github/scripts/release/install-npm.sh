#!/usr/bin/env bash
set -Eeuo pipefail

version=12.2.3
sha512=a2f98d4517bbe89bdca7513a88e78f43a1fd66be1730eaea81f69e18d86d46f3f75d29762e8fdaf42d4de7f8d194b2ebb2a09e9bfa268067591e96796baca7d5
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
