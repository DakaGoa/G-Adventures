#!/usr/bin/env bash
# Puts the website together in OUT_DIR: the app's own screen (ui/) running on web.js, the download page,
# and the hike list DATA_JSON made by `cargo run --example site_data`. Used by .github/workflows/site.yml.
# usage: web/build.sh OUT_DIR DATA_JSON
set -euo pipefail
out=$1
data=$2
web=$(dirname "$0")
rm -rf "$out"
mkdir -p "$out"
cp -r "$web"/../ui/. "$out"/
cp -r "$web"/web.js "$web"/download.html "$web"/site.css "$web"/img "$out"/
cp "$data" "$out"/data.json
# the app's page, with the site's meta tags and the browser stand-in for the Rust core before prefs.js
sed -i -e "/<script src=\"prefs.js\"><\/script>/{r $web/head.html" -e 'd}' "$out"/index.html
grep -q '<script src="web.js">' "$out"/index.html || { echo "ui/index.html no longer loads prefs.js as expected" >&2; exit 1; }
