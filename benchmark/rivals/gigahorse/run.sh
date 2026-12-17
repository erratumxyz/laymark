#!/usr/bin/env bash
# Rebuild data/gigahorse.jsonl: build Gigahorse e5a3a26 from source in Docker, run the storage
# client on every benchmark contract, and convert its output. Needs Docker with 6 GB of memory.
# Takes about five hours on an Apple M4. The stage times it logs are what data/gigahorse.jsonl records; set
# REF_PREDS to a laymark prediction file from the same machine to refresh ref_wall_ms. The predictions in
# data/gigahorse.jsonl are from a run of this revision on GitHub Actions, in the published souffle24
# dependencies image; its wall_ms values are the stage times of the earlier run at 96a8bb7 on the M4.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bench="$(cd "$here/../.." && pwd)"
work="$bench/out/gigahorse"
rev=e5a3a26a13bb6684bf66dad68a78546bbd623473
mkdir -p "$work/hex"
if [ ! -d "$work/src" ]; then
  git clone --quiet https://github.com/nevillegrech/gigahorse-toolchain.git "$work/src"
  git -C "$work/src" checkout --quiet "$rev"
  git -C "$work/src" submodule update --quiet --init --recursive
fi
cd "$work/src"
# The published images are older than this revision, so both are built here.
docker build -t gigahorse-deps:souffle24 docker/dependencies/souffle24
sed 's|^FROM .*|FROM gigahorse-deps:souffle24|' docker/linux/Dockerfile > "$work/Dockerfile"
docker build -t gigahorse:e5a3a26 -f "$work/Dockerfile" .

python3 - "$bench/data/holdout.jsonl" "$work/hex" <<'PY'
import json, sys, pathlib
for l in open(sys.argv[1]):
    r = json.loads(l)
    pathlib.Path(sys.argv[2], r["id"].replace(":", "_") + ".hex").write_text(r["code"].removeprefix("0x"))
PY
G=/opt/gigahorse/gigahorse-toolchain
# -O1 instead of -O3 for the compiled client: the same analysis, and it fits in 6 GB.
docker run --rm -u 0 --entrypoint bash -v "$work:/work" \
  -v "$here/storage_layout.dl:$G/clients/storage_layout.dl:ro" gigahorse:e5a3a26 -c \
  "sed -i 's/-O3 /-O1 /' /usr/local/bin/souffle-compile.py && \
   $G/gigahorse.py -C $G/clients/storage_layout.dl -T 60 -j 2 -w /work/run --cache_dir /work/cache /work/hex" \
  | tee "$work/run.log"
python3 "$here/collect.py" "$bench/data/holdout.jsonl" "$work/run" "$work/run.log" "$work/gigahorse.jsonl" ${REF_PREDS:+"$REF_PREDS"}
echo "wrote $work/gigahorse.jsonl"
