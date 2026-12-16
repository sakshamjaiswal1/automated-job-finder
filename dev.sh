#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
mkdir -p private
if [ ! -f private/profile.json ]; then
  cp profile.example.json private/profile.json
  echo "Created an example profile. Customize private/profile.json before scanning."
fi
if [ ! -d client/node_modules ]; then (cd client && npm ci); fi
cargo build --manifest-path server/Cargo.toml --locked
server/target/debug/automated-job-finder serve &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
(cd client && npm run dev -- --strictPort)
