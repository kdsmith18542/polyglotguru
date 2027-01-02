# Development

How to build, test and release the PCARA engine.

## Layout

| Path | Contents |
| --- | --- |
| `crates/pcara-*` | Rust workspace: CLI, parser/analyzers, semantic graph, bridges, export, extension SDK, store, rules, CryptoSec, AI and PolyForge |
| `schemas/` | Published JSON Schemas; see [CONTRACTS.md](CONTRACTS.md) |
| `fixtures/` | Test inputs for scans, contracts, CryptoSec and PolyForge |
| `fuzz/` | Separate Cargo workspace for fuzz targets (compiled by CI, not fuzzed continuously) |
| `scripts/` | Benchmarks, corpus generation, SBOM/release packaging and release/ops policy tests |
| `services/`, `frontend/`, `database/` | [Legacy v1 application](LEGACY-V1.md) |
| `docs/` | Guides, references and decision records |
| `.github/workflows/` | CI, nightly Apple silicon and manual release workflows |

`rust-toolchain.toml` pins Rust `1.100.1`. The minimum supported version is
`1.90`, declared in `Cargo.toml`.

## Prerequisites

- Rust `1.100.1` via `rustup` (`rust-toolchain.toml` selects it automatically;
  CI also tests the 1.90 MSRV).
- Git and Python 3 for benchmarks, fixtures, packaging and policy tests.
- Docker only for the legacy v1 stack, the v1 config tests and the Linux-only
  CryptoSec gVisor worker-sandbox job.
- `cargo-audit` and `cargo-deny` for the local supply-chain checks.

## Building and testing

From the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked -p pcara-cli
cargo run --quiet --locked -p pcara-cli -- doctor --json
```

Install-smoke the CLI into a temporary root:

```sh
cargo install --path crates/pcara-cli --locked --root /tmp/pcara-install
/tmp/pcara-install/bin/pcara doctor
```

Fuzz targets and supply chain:

```sh
cargo check --manifest-path fuzz/Cargo.toml --locked
cargo audit
cargo deny check
python3 scripts/benchmark.py --pcara target/release/pcara --json
```

Coverage uses `cargo-llvm-cov` and enforces the same thresholds as CI
(lines/functions ≥ 80%, regions ≥ 75%):

```sh
cargo llvm-cov --workspace --locked --lcov --output-path lcov.info \
  --fail-under-functions 80 --fail-under-lines 80 --fail-under-regions 75
```

Release and benchmark policy tests:

```sh
python3 scripts/test_release_ops.py
python3 scripts/test_cryptosec_benchmark.py
python3 scripts/cryptosec_benchmark.py --offline
```

The legacy v1 checks need Docker and Node; CI runs them in `v1-config` (`node
--test frontend/tests/contracts.test.cjs`, the API gateway policy tests and
`pip-audit` against the hash-pinned requirements). The optional CryptoSec
worker sandbox job installs pinned `runsc` and BusyBox, then verifies rootful
and rootless worker conformance on Linux.

## Continuous integration

`.github/workflows/ci.yml` runs on pushes to `main`, pull requests and manual
dispatches. Actions are pinned to full commit SHAs with their version/ref in a
comment; Dependabot updates Actions and grouped Cargo dependencies weekly.

| Job | What it checks |
| --- | --- |
| `rust` | Linux x64 full gate: fmt, clippy `-D warnings`, workspace tests, release build, `doctor`, `cargo install` smoke, scan/validate every fixture, CryptoSec audit/report/bundle/verify/gate/compare/sidecar flow, schema drift, workspace verify/inspect and benchmark thresholds |
| `platform-tests` | Native `cargo test --workspace --locked` on Linux ARM64 (`ubuntu-24.04-arm`), macOS Intel (`macos-26-intel`), Apple silicon (`macos-15`) and Windows (`windows-latest`) |
| `package` | Builds the five release targets natively on Linux x64/ARM64, macOS Intel/Apple silicon and Windows, then runs `scripts/package_release.py`, uploading archives (`.tar.gz`/`.zip`) and per-archive `.sha256` artifacts (`pcara-dist-<target>`) |
| `cross-verify` | Downloads each CI-built archive, verifies its SHA-256, archive layout and members, then runs the packaged `pcara doctor --json` on that native platform |
| `supply-chain` | `cargo audit` and `cargo deny check` (advisories, licenses, bans, sources) |
| `coverage` | `cargo llvm-cov` LCOV collection with function/line/region thresholds; uploads `coverage-lcov` |
| `fuzz-check` | Compiles the fuzz targets with `--locked` |
| `msrv` | Runs workspace tests on Rust 1.90 |
| `worker-sandbox` | Pinned gVisor/BusyBox CryptoSec worker conformance, rootful and rootless |
| `release-policy` | Release/ops packaging and image-pin policy plus offline CryptoSec benchmark checks |
| `v1-config` | Legacy v1 Compose profile, JWT fail-closed, UI contract, RAG/job lifecycle/hardening policy and locked Python dependency audit |

`.github/workflows/apple-silicon.yml` runs nightly on `macos-latest` (Apple
silicon): workspace tests, `aarch64-apple-darwin` release build, packaging,
checksum verification and a packaged `pcara doctor --json` smoke check. It is
not required for pull requests.

## Releases

Release archives are produced by CI on every push to `main` (and validated on
pull requests) for `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-apple-darwin`, `aarch64-apple-darwin` and `x86_64-pc-windows-msvc`.
Each archive contains the `pcara` binary, all published `schemas/`, `LICENSE`,
`NOTICE`, `THIRD_PARTY.md`, `sbom.cdx.json`, `CHANGELOG.md` and `README.md`;
each has a `.sha256` file.

`.github/workflows/release.yml` is manual (`workflow_dispatch`) and publishes
only artifacts that a successful `ci.yml` push run built and cross-verified for
the same `main` commit. Nothing is rebuilt in the release workflow, and pushing
a tag alone does not publish a release.

1. Update the workspace version in `Cargo.toml` and add a matching
   `CHANGELOG.md` section (for example `## [0.2.0]`), leaving nothing under
   `Unreleased`. Run `python3 scripts/generate_sbom.py`, with `GENERATED_ON` in
   that script set to today. The release workflow refuses a release that still
   has unreleased entries or whose dependency lists do not match `Cargo.lock`.
2. Merge to `main` and wait for CI to pass. The release tag must be
   `v<Cargo.toml workspace.package.version>`.
3. Rehearse the checks (validates branch, tag, version, CI run, all five
   CI-built archives, checksums, changelog and that the tag does not exist):

   ```sh
   gh workflow run release.yml -f tag=v0.2.0
   ```

4. Create the draft release:

   ```sh
   gh workflow run release.yml -f tag=v0.2.0 -f publish=true
   ```

The draft release contains all archives, per-archive `.sha256` files and a
combined `SHA256SUMS`. Sign it offline before
publishing, as described in [RELEASE-SIGNING.md](RELEASE-SIGNING.md).

## Notes

- CI uses local fixtures and recorded inputs. It calls no AI provider or
  blockchain.
- `cross-verify` checks that each packaged binary starts. The full fixture and
  CryptoSec checks run only on Linux x64.
- Release archives are not code-signed or notarized for macOS or Windows.
