#!/usr/bin/env sh
set -eu

cargo_bin="${CARGO_BIN:-$HOME/.cargo/bin/cargo}"

"$cargo_bin" run -p devbrowser-app --bin devbrowser-preview -- --incognito "$@"

