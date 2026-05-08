#!/usr/bin/env sh
set -eu

cargo_bin="${CARGO_BIN:-$(command -v cargo || true)}"
if [ -z "$cargo_bin" ]; then
  echo "error: cargo not found. Install Rust from https://rustup.rs, then run this script again." >&2
  exit 1
fi

"$cargo_bin" run -p devbrowser-app --bin devbrowser-preview -- --incognito "$@"
