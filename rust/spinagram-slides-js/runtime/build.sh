#!/usr/bin/env bash
# Rebuilds runtime.js (React 19.2 + react-reconciler 0.33 + host config) with bun. bun is a contributor tool: the committed
# runtime.js is what the wheels ship, and CI rebuilds it and fails on any diff.
set -euo pipefail
cd "$(dirname "$0")"
bun install --frozen-lockfile
cat host.js > .bundle-entry.js
bun build entry.js --target=browser --format=iife --minify --define 'process.env.NODE_ENV="production"' --outfile=.entry.min.js
cat host.js .entry.min.js > runtime.js
rm -f .bundle-entry.js .entry.min.js
echo "runtime.js: $(wc -c < runtime.js) bytes"
