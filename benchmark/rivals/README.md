# Rivals

Every open-source tool we found that recovers storage variables from bytecode alone, run at its latest release (or latest commit where there is none) with the settings that score best. Each adapter turns the tool's output into the same records laymark prints: slot, byte offset, byte width and kind (`scalar`, `map`, `dyn_array`, `bytes`). A contract gets 60 seconds; past that it scores as an empty answer.

| Tool | Version | How it runs | Settings |
| --- | --- | --- | --- |
| Gigahorse | 96a8bb7 (source) | `gigahorse/run.sh`, Docker | `storage_layout.dl` reads the storage modelling library (`StorageVariable`, `TightlyPackedVariable`, mapping and array constructs, inferred types); `-T 60 -j 2` |
| heimdall-rs | 0.9.3 (release binary) | `heimdall/heimdall_storage.py` | `decompile --include-yul --skip-resolving -t 55000`, slots and selectors parsed from the Yul output, which keeps raw slot numbers |
| evmole | 0.10.1 (PyPI) | `evmole_storage.py` | `contract_info(code, storage=True)`, no time cap of its own |
| storage-layout-extractor | 61f31ae (source) | `smlxl/` line server | conflicted and unknown types dropped (`SLE_CONFLICTS=drop`), which scores higher than keeping them as full words |
| sevm | 0.7.4 (npm) | `sevm/sevm_server.mjs` line server | variables and mappings by slot; sevm reports no byte offsets |

`run.sh` runs heimdall-rs and evmole live. Gigahorse takes about two hours in Docker, so its predictions ship in `data/gigahorse.jsonl` with the wall time of each contract and laymark's time on the same machine; `gigahorse/run.sh` rebuilds them from source. storage-layout-extractor and sevm score well below the others on every slice (see `REPORT.md`), so they are not in the README table.

storage-layout-extractor and sevm are not in `run.sh`. To score them, from the repository root after `run.sh`:

```sh
cargo build --release --manifest-path benchmark/rivals/smlxl/Cargo.toml
SLE_CONFLICTS=drop python3 benchmark/run_lineserver.py benchmark/data/holdout.jsonl benchmark/out/sle.jsonl \
  --timeout 60 -- benchmark/rivals/smlxl/target/release/sle-cli
curl -fsSL https://registry.npmjs.org/sevm/-/sevm-0.7.4.tgz | tar xz -C benchmark/rivals/sevm
python3 benchmark/run_lineserver.py benchmark/data/holdout.jsonl benchmark/out/sevm.jsonl \
  --timeout 60 -- node benchmark/rivals/sevm/sevm_server.mjs
python3 benchmark/score.py benchmark/data/holdout.jsonl laymark=benchmark/out/laymark.jsonl \
  storage-layout-extractor=benchmark/out/sle.jsonl sevm=benchmark/out/sevm.jsonl --ref laymark
```

The first needs a Rust toolchain that builds the extractor from its pinned commit; the second needs Node.js.

heimdall-rs runs with no network (a sandbox profile on macOS, `unshare -rn` on Linux), so it cannot look up signatures while it is timed; the adapter says so on stderr when neither is available.

What each time covers: laymark and evmole are timed from request to answer over a pipe, after one warm-up call. heimdall-rs has no server mode, so its time includes starting the process. Gigahorse's time is the sum of the stage times it logs for the contract.
