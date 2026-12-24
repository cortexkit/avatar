#!/usr/bin/env bash
# Builds dist/fonso-avatars.js: the shipped generators and the 3D renderer as
# one classic script that a page loads or carries inline, with nothing to
# fetch. Needs the wasm32-unknown-unknown Rust target and the wasm-bindgen
# command of the version Cargo.toml pins.
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release --locked --target wasm32-unknown-unknown
# Ask cargo where it builds, which a build machine may have moved.
target_dir=$(cargo metadata --locked --format-version 1 --no-deps |
    sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
bound=$(mktemp -d)
trap 'rm -rf "$bound"' EXIT
wasm-bindgen --target no-modules --no-typescript --remove-name-section \
    --remove-producers-section --out-dir "$bound" \
    "$target_dir/wasm32-unknown-unknown/release/avatar_browser.wasm"
mkdir -p dist
python3 - "$bound" <<'P'
import base64, gzip, json, pathlib, sys
bound = pathlib.Path(sys.argv[1])
worker = (bound / "avatar_browser.js").read_text() + pathlib.Path("src/worker.js").read_text()
module = (bound / "avatar_browser_bg.wasm").read_bytes()
# Without a time stamp in the archive, the same sources give the same file.
packed = gzip.compress(module, 9, mtime=0)
page = pathlib.Path("src/page.js").read_text()
# "<\/" so that a page can carry the script inline.
for mark, text in (("@@WORKER@@", json.dumps(worker).replace("</", "<\\/")),
                   ("@@MODULE@@", json.dumps(base64.b64encode(packed).decode()))):
    assert page.count(f'"{mark}"') == 1, mark
    page = page.replace(f'"{mark}"', text)
out = pathlib.Path("dist/fonso-avatars.js")
out.write_text(page)
print(f"wrote {out}: {len(page)} bytes, the module {len(module)}")
P
cp example.html dist/
