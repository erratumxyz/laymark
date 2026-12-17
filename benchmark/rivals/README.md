# Rivals

Every open-source tool we found that recovers storage variables from bytecode alone, run at its latest release (or latest commit where there is none) through an adapter we wrote. Each adapter turns the tool's output into the same records laymark prints: slot, byte offset, byte width and kind (`scalar`, `map`, `dyn_array`, `bytes`). The Settings column lists every option we set. evmole has no storage options; where a tool offered a choice that changes its score (storage-layout-extractor's conflicting types), we scored both ways and kept the better one. A contract gets 60 seconds; past that it scores as an empty answer. heimdall-rs also gets a memory ceiling of 2 GB of resident memory, because it can pass 7 GB on a contract it does not finish; the adapter stops it there and the contract scores the same way.

| Tool | Version | How it runs | Settings |
| --- | --- | --- | --- |
| Gigahorse | e5a3a26 (source) | `gigahorse/run.sh`, Docker | `storage_layout.dl` reads the storage modelling library (`StorageVariable`, `TightlyPackedVariable`, mapping and array constructs, inferred types); `-T 60 -j 2` |
| heimdall-rs | 0.9.3 (release binary) | `heimdall/heimdall_storage.py` | `decompile --include-yul --skip-resolving -t 55000`, slots and selectors parsed from the Yul output, which keeps raw slot numbers; stopped at 60 s or 2 GB (`--max-rss-mb`) |
| evmole | 0.10.1 (PyPI) | `evmole_storage.py` | `contract_info(code, storage=True)`, no time cap of its own |
| storage-layout-extractor | 61f31ae (source) | `smlxl/` line server | conflicted and unknown types dropped (`SLE_CONFLICTS=drop`), which scores higher than keeping them as full words |
| sevm | 0.7.4 (npm) | `sevm/sevm_server.mjs` line server | variables and mappings by slot; sevm reports no byte offsets |

`run.sh` runs laymark, evmole and heimdall-rs live on every shipped contract. Gigahorse needs Docker and several hours, so its predictions ship in `data/gigahorse.jsonl`; `gigahorse/run.sh` rebuilds them from source. The shipped file carries the wall time of each contract and laymark's time on the same machine, which is what Gigahorse's time ratio divides by. storage-layout-extractor and sevm score well below the others on every slice (see `REPORT.md`), so they are not in the README table.

storage-layout-extractor and sevm are not in `run.sh`. To score them, from the repository root after `run.sh`:

```sh
cargo build --release --manifest-path benchmark/rivals/smlxl/Cargo.toml
SLE_CONFLICTS=drop python3 benchmark/run_lineserver.py benchmark/data/holdout.jsonl benchmark/out/sle.jsonl \
  --timeout 60 -- benchmark/rivals/smlxl/target/release/sle-cli
curl -fsSL https://registry.npmjs.org/sevm/-/sevm-0.7.4.tgz | tar xz -C benchmark/rivals/sevm
python3 benchmark/run_lineserver.py benchmark/data/holdout.jsonl benchmark/out/sevm.jsonl \
  --timeout 60 -- node benchmark/rivals/sevm/sevm_server.mjs
python3 benchmark/score.py benchmark/data/holdout.jsonl laymark=benchmark/out/laymark.jsonl \
  storage-layout-extractor=benchmark/out/sle.jsonl sevm=benchmark/out/sevm.jsonl --ref laymark \
  --exclude-slots benchmark/excluded_slots.txt
```

The first needs a Rust toolchain that builds the extractor from its pinned commit; the second needs Node.js.

What each time covers: laymark and evmole are timed from request to answer over a pipe, after one warm-up call; evmole runs in a Python process, so its time includes the Python call. `evmole-native/` times the same storage pass in process through evmole's Rust crate (`cargo run --release --manifest-path benchmark/rivals/evmole-native/Cargo.toml -- benchmark/data/holdout.jsonl out.jsonl`), so the two can be compared; it is built with the release profile evmole itself ships. heimdall-rs has no server mode, so its time includes starting the process. Gigahorse's time is the sum of the stage times it logs for the contract.
