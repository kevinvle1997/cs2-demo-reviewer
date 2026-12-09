#!/usr/bin/env bash
# Downloads a public sample demo and radar data into ./assets.
#  - Demo: awpy's test fixture "valve-de_mirage-472514809" (84 MB, Valve MM demo)
#  - Radar PNGs + world-to-radar offsets: awpy-data release (pinned)
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p assets
AWPY_DATA=https://github.com/pnxenopoulos/awpy-data/releases/download/2000952
DEMO=https://github.com/pnxenopoulos/awpy-fixtures/releases/download/valve-de_mirage-472514809/valve-de_mirage-472514809.dem
DEMO_SHA=2e0a4f9aa257af9d8e2c934dcbd6cb6a8c48483c264904ecc27218dd7d360506

[ -f assets/map_data.json ] || curl -fsSL -o assets/map_data.json "$AWPY_DATA/map_data.json"
if [ ! -f assets/de_mirage.png ]; then
  tmp=$(mktemp -d)
  curl -fsSL -o "$tmp/images.zip" "$AWPY_DATA/images.zip"
  unzip -q -j -o "$tmp/images.zip" 'radars/*' -d assets
  rm -rf "$tmp"
fi
if [ ! -f assets/mirage.dem ]; then
  curl -fL -o assets/mirage.dem "$DEMO"
  echo "$DEMO_SHA  assets/mirage.dem" | sha256sum -c -
fi
echo "assets ready"
