#!/usr/bin/env sh
set -eu

missing=0

if ! command -v rustc >/dev/null 2>&1; then
  echo "missing: rustc"
  missing=1
else
  rustc --version
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "missing: cargo"
  missing=1
else
  cargo --version
fi

if ! command -v node >/dev/null 2>&1; then
  echo "missing: node"
  missing=1
else
  node --version
fi

if ! command -v cmake >/dev/null 2>&1; then
  echo "missing: cmake"
  missing=1
else
  cmake --version | head -n 1
fi

if ! command -v ninja >/dev/null 2>&1; then
  echo "missing: ninja"
  missing=1
else
  ninja --version
fi

exit "$missing"
