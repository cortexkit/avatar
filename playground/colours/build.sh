#!/bin/sh
# Builds the colour-scheme playground: compiles the shipped generators to
# WebAssembly (release, optimised for size) and writes dist/colours.html, one
# self-contained page with the module embedded as base64, so it opens
# straight from disk. Needs the wasm32-unknown-unknown Rust target
# (rustup target add wasm32-unknown-unknown).
set -eu

here=$(cd "$(dirname "$0")" && pwd)
cd "$here"

cargo build --release --target wasm32-unknown-unknown
# Ask cargo where it builds, which a build machine may have moved.
target_dir=$(cargo metadata --format-version 1 --no-deps |
  sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
wasm=$target_dir/wasm32-unknown-unknown/release/avatar_colour_playground.wasm
if [ ! -f "$wasm" ]; then
  echo "build.sh: no module at $wasm" >&2
  exit 1
fi

mkdir -p dist
out=dist/colours.html
{
  # The page up to the placeholder line, the module, then the rest.
  sed '/@@WASM_BASE64@@/,$d' page.html
  base64 < "$wasm" | tr -d '\n'
  printf '\n'
  sed '1,/@@WASM_BASE64@@/d' page.html
} > "$out.tmp"
mv "$out.tmp" "$out"

wasm_bytes=$(wc -c < "$wasm" | tr -d ' ')
page_bytes=$(wc -c < "$out" | tr -d ' ')
echo "wrote $here/$out ($page_bytes bytes; module $wasm_bytes bytes)"
