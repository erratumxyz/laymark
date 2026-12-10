# Contributing

Open an issue before a large change. Report vulnerabilities as described in [SECURITY.md](SECURITY.md), not in an issue.

A pull request passes these:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

A change that moves a number in the benchmark table updates the table in the same pull request:

```sh
bash benchmark/run.sh && python3 benchmark/check.py
```

Unless you state otherwise, any contribution you submit for inclusion in this work, as defined in the Apache-2.0 licence, is dual licensed under Apache-2.0 and MIT, without additional terms.
