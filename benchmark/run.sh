#!/usr/bin/env bash
# Run laymark, heimdall-rs and evmole on the pinned data, add Gigahorse from its shipped
# predictions, score them, and write results.md, which holds the README benchmark table and nothing else.
#
# Needs: cargo, python3 (3.10 or newer), curl, and network access to fetch the rivals once.
# Takes about 8 minutes, most of it heimdall-rs. Rival outputs land in benchmark/out/.
# Gigahorse needs Docker and several hours, so its predictions ship in data/gigahorse.jsonl and its
# time, from a run on its own over 300 of the contracts, in data/gigahorse-timing.jsonl.
set -euo pipefail
cd "$(dirname "$0")"
rm -f results.md plain.md

# Every file in data/ is listed in SHA256SUMS, and every listed file matches.
(
  cd data
  shasum -a 256 -c SHA256SUMS
  diff <(find . \( -type f -o -type l \) ! -name SHA256SUMS | sed 's|^\./||' | sort) \
       <(sed 's/^[0-9a-f]* [ *]//; s|^\./||' SHA256SUMS | sort)
)
cargo build --release --locked --manifest-path ../Cargo.toml
mkdir -p out bin

# evmole 0.10.1 from PyPI, in its own virtual environment.
if [ "$(.venv/bin/python -c 'import importlib.metadata as m; print(m.version("evmole"))' 2>/dev/null)" != 0.10.1 ]; then
  rm -rf .venv
  python3 -m venv .venv
  .venv/bin/python -m pip install --quiet evmole==0.10.1
fi

# heimdall-rs 0.9.3 release binary, checked against its published digest.
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)  asset=heimdall-linux-amd64 sum=8d58c97f56d584d5d0737d0d0895fc8c68b7b8b2b680f2a7842245789f0b4868 ;;
  Linux-aarch64) asset=heimdall-linux-arm64 sum=ef1d236e5e194e1722e12552b66303d3172e0c4cc267b096f7bc8a053f168df8 ;;
  Darwin-x86_64) asset=heimdall-macos-amd64 sum=5fd05a7ef935896592a81c99db031e887369897d482c408eb86ccdd53310be53 ;;
  Darwin-arm64)  asset=heimdall-macos-arm64 sum=c279e92aa5a2178cb6327861f206eddee5d53209bb19a863915159b844cc0d23 ;;
  *) echo "run.sh: no heimdall-rs 0.9.3 build for $(uname -sm)" >&2; exit 1 ;;
esac
if ! echo "$sum  bin/heimdall" | shasum -a 256 -c --status 2>/dev/null; then
  curl -fsSL -o bin/heimdall "https://github.com/Jon-Becker/heimdall-rs/releases/download/0.9.3/$asset"
  echo "$sum  bin/heimdall" | shasum -a 256 -c --quiet
  chmod +x bin/heimdall
fi

# One contract at a time, a 60 s ceiling each. laymark and evmole are timed from request to
# answer over a pipe after one warm-up call; heimdall-rs has no server mode, so its time includes
# starting the process.
data=data/holdout.jsonl
python3 run_lineserver.py "$data" out/laymark.jsonl --timeout 60 -- ../target/release/laymark --serve
.venv/bin/python rivals/evmole_storage.py "$data" out/evmole.jsonl --timeout 60

# heimdall-rs, one process per contract (it has no server mode). It runs with --skip-resolving, so it
# does not look up signatures online, and with no sandbox, as every other tool does.
HEIMDALL_BIN="$PWD/bin/heimdall" python3 rivals/heimdall/heimdall_storage.py "$data" out/heimdall.jsonl --jobs 1 --timeout 60

version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
python3 score.py "$data" laymark=out/laymark.jsonl Gigahorse=data/gigahorse.jsonl \
  heimdall-rs=out/heimdall.jsonl evmole=out/evmole.jsonl --ref laymark \
  --versions laymark=$version Gigahorse=96a8bb7 heimdall-rs=0.9.3 evmole=0.10.1 \
  --timing Gigahorse=data/gigahorse-timing.jsonl --exclude-slots excluded_slots.txt \
  --json out/results.json --table results.md --plain-table plain.md
