# Performance, coverage and fuzzing

This page covers the engine's own quality gates. Detection accuracy is measured
separately: [G2-CORPUS.md](G2-CORPUS.md) for cross-language links and
[CRYPTOSEC-BENCHMARK.md](CRYPTOSEC-BENCHMARK.md) for security rules.

## Scan performance

`scripts/benchmark.py` generates three synthetic repositories of Python,
TypeScript, Protobuf and OpenAPI files, then scans each one cold:

```sh
cargo build --release --locked -p pcara-cli
python3 scripts/benchmark.py --pcara target/release/pcara --json
```

Results from one run on a Linux x86_64 workstation, against the limits CI
enforces:

| Tier | Files | Symbols | Time | Peak memory | Time limit | Memory limit |
|---|---:|---:|---:|---:|---:|---:|
| Small | 28 | 92 | 0.044 s | 14 MiB | 5 s | 128 MiB |
| Medium | 212 | 812 | 0.116 s | 30 MiB | 15 s | 256 MiB |
| Large | 1,032 | 4,052 | 0.489 s | 101 MiB | 45 s | 512 MiB |

The limits are generous so that CI catches runaway scans without failing on a
slow machine. The generated code is regular and clean, so these numbers do not
predict the speed on an arbitrary repository.

## Coverage

CI fails below 80% of lines, 80% of functions or 75% of regions:

```sh
cargo llvm-cov --workspace --locked --lcov --output-path lcov.info \
  --fail-under-functions 80 --fail-under-lines 80 --fail-under-regions 75
```

## Dependency checks

```sh
cargo audit
cargo deny check
```

`deny.toml` allows only permissive licenses and the crates.io registry.
Duplicate versions are warnings.

## Fuzzing

The targets in [`fuzz/`](../fuzz/README.md) cover the places where untrusted
input enters the engine. CI compiles them; run them locally with `cargo fuzz`.

| Target | Input |
|---|---|
| `parse_python` | Python source |
| `parse_typescript` | TypeScript and TSX source |
| `extract_bridges` | Source, Protobuf, schema, header and config files |
| `validate_json` | Snapshot and graph JSON |
| `verify_bundle` | CryptoSec report bundles and key lists |
| `parse_forge_test_results` | Recorded Forge test output |
