#!/bin/sh
# Saves the installed container CLI's help dumps as a test fixture:
#   tests/fixtures/<version>/{container,build,builder,cluster}.json
set -eu
cd "$(dirname "$0")"
bin=$(command -v container)
prefix=$(cd "$(dirname "$(realpath "$bin")")/.." && pwd)
version=$(container system version --format json | sed -E 's/.*"version":"([^"]+)".*/\1/')
mkdir -p "$version"
container --experimental-dump-help > "$version/container.json"
for plugin in build builder cluster; do
    "$prefix/libexec/container/plugins/$plugin/bin/$plugin" --experimental-dump-help > "$version/$plugin.json"
done
echo "saved tests/fixtures/$version; add \"$version\" to fixture_versions() in tests/schema.rs"
