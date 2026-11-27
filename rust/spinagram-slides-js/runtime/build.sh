#!/usr/bin/env bash
# Rebuilds runtime.js (React 19.2 + react-reconciler 0.33 + host config) and tailwind.js (tailwindcss compile()) with bun. bun is a contributor tool: the committed
# runtime.js is what the wheels ship, and CI rebuilds it and fails on any diff.
set -euo pipefail
cd "$(dirname "$0")"
bun install --frozen-lockfile
cat host.js > .bundle-entry.js
bun build entry.js --target=browser --format=iife --minify --define 'process.env.NODE_ENV="production"' --outfile=.entry.min.js
cat host.js .entry.min.js > runtime.js
rm -f .bundle-entry.js .entry.min.js
# Tailwind v4 compile() with its stylesheets embedded: a separate file, evaluated only for decks that import tailwindcss
TW_VERSION="$(bun -e 'console.log(require("tailwindcss/package.json").version)')"
sed "s/__TW_VERSION__/${TW_VERSION}/" tailwind-entry.js > .tailwind-entry.js
bun build .tailwind-entry.js --target=browser --format=iife --minify --define 'process.env.NODE_ENV="production"' --outfile=tailwind.js
rm -f .tailwind-entry.js
echo "tailwind.js: $(wc -c < tailwind.js) bytes"
echo "runtime.js: $(wc -c < runtime.js) bytes"
