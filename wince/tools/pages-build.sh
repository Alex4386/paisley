#!/usr/bin/env bash
# Cloudflare Pages build (root directory: wince, output: dist). The build image has Node but not
# necessarily Rust with the wasm32 target, so install it with rustup when missing.
set -euo pipefail

if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi
rustup target add wasm32-unknown-unknown

npm ci
npm run build
