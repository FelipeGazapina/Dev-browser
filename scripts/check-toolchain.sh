#!/usr/bin/env sh
set -eu

missing=0

if ! command -v rustc >/dev/null 2>&1; then
  echo "missing required: rustc"
  missing=1
else
  rustc --version
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "missing required: cargo"
  missing=1
else
  cargo --version
fi

if ! command -v node >/dev/null 2>&1; then
  echo "missing optional: node (needed for tools/session-test/server.js)"
else
  node --version
fi

if ! command -v cmake >/dev/null 2>&1; then
  echo "missing optional: cmake (needed for the CEF spike only)"
else
  cmake --version | head -n 1
fi

if ! command -v ninja >/dev/null 2>&1; then
  echo "missing optional: ninja (needed for the CEF spike only)"
else
  ninja --version
fi

exit "$missing"
