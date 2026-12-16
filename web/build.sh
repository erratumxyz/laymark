#!/usr/bin/env bash
# Builds the browser playground into web/dist: the wasm module, the name tables as one fetched
# file, and the static page. Run from anywhere; needs the wasm32-unknown-unknown target.
set -euo pipefail
cd "$(dirname "$0")"

mkdir -p target
cargo build --locked --release --target wasm32-unknown-unknown --message-format=json > target/build.json

rm -rf dist
mkdir -p dist
cp -R site/. dist/
cp target/wasm32-unknown-unknown/release/laymark_web.wasm dist/

# build.rs of the laymark crate writes the three name tables; the build log says where.
python3 - <<'PY'
import json, re, struct, sys
# When the checkout folder is itself called laymark, cargo prints the package id without the
# "laymark@" prefix, so match on the output folder instead: build/laymark/<hash>/out (older
# cargo versions used build/laymark-<hash>/out).
here = re.compile(r"[/\\]build[/\\]laymark(?:-[0-9a-f]{16}|[/\\][0-9a-f]{16})[/\\]out$")
out = None
for line in open("target/build.json"):
    m = json.loads(line)
    if m.get("reason") == "build-script-executed" and here.search(m["out_dir"]):
        out = m["out_dir"]
if out is None:
    sys.exit("build.sh: no laymark build script output in target/build.json")
tables = [open(f"{out}/{n}.bin", "rb").read() for n in ("w1", "w20", "w32")]
with open("dist/names.bin", "wb") as f:
    f.write(struct.pack("<3I", *map(len, tables)))
    for t in tables:
        f.write(t)
PY

# The sample bytecode behind the "use an example" button is the repo's own example file.
python3 - <<'PY2'
code = "".join(open("../examples/Packed.hex").read().split())
code = code.removeprefix("0x")
open("dist/example.js", "w").write('export default "' + code + '";\n')
PY2

version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -n 1)
sed -i.bak "s/__VERSION__/$version/g" dist/index.html && rm dist/index.html.bak
ls -l dist
