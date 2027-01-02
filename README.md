# Polyglot.Guru: PCARA engine

[![CI](https://github.com/kdsmith18542/polyglotguru/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kdsmith18542/polyglotguru/actions/workflows/ci.yml)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-orange?logo=rust)](rust-toolchain.toml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

PCARA (Polyglot Codebase Analyzer & Refactor Assistant) is the local analysis
engine behind Polyglot.Guru. It reads a repository that mixes languages, maps
its files, symbols and cross-language links into a graph, and runs security
checks over the result. It works offline by default, and the analysis commands
never execute the code they read.

> **Pre-1.0.** Schemas and commands may still change. Findings are candidates
> for human review, not confirmed defects, and no output replaces a
> professional audit.

## What it does

- **Scan:** parses Python, TypeScript/TSX, Rust and Solidity with Tree-sitter,
  resolves imports across files and reads Cargo manifests. Writes a snapshot
  and a graph as deterministic, schema-validated JSON.
- **Cross-language links:** connects HTTP/OpenAPI, Protobuf/gRPC, Tauri, C
  FFI, message-queue, shared-config and generated-code endpoints, each with its
  evidence and a confirmed or candidate state.
- **Query and impact:** answers graph questions and shows what a changed file
  or symbol can affect.
- **Check:** runs open rules for Rust node, consensus and wallet code and for
  Solidity, and lists cryptography that a quantum computer could break.
- **[CryptoSec](docs/CRYPTOSEC.md):** optional static audits of EVM, Rust and
  mixed projects, with triage, reports, policy gates and signed bundles.
- **[PolyForge](docs/POLYFORGE.md):** optional workspace, task and
  affected-package planning for polyglot repositories.
- **[MCP server](docs/MCP.md)** for AI coding tools, and a
  **[local dashboard](docs/UI.md)** for browsing results.

## Install

### Download a release

Published versions are on the
[releases page](https://github.com/kdsmith18542/polyglotguru/releases), with
archives for Linux and macOS (x86-64 and ARM64) and Windows (x86-64). Unpack
one, put `pcara` on your `PATH` and run `pcara doctor`. If none is listed yet,
build from source.

- Check the archive against its `.sha256` file, for example with
  `sha256sum -c`. [RELEASE-SIGNING.md](docs/RELEASE-SIGNING.md) covers signatures.
- Linux archives need glibc 2.39 and OpenSSL 3, as in Ubuntu 24.04. Build from
  source on older systems.
- The programs are not signed with an Apple or Microsoft certificate, so macOS
  and Windows may warn before running them.

### Build from source

You need Git and Rust 1.90 or newer. [`rustup`](https://rustup.rs) installs the
pinned toolchain automatically.

```sh
git clone https://github.com/kdsmith18542/polyglotguru.git
cd polyglotguru
cargo install --path crates/pcara-cli --locked
pcara doctor
```

No database, container runtime, network access or AI provider is needed.

## Quick start

```sh
# Scan a repository; writes pcara-out/snapshot.json and pcara-out/graph.json
pcara scan path/to/repo --allow-partial

# Scan and run the rules; adds findings.json, findings.sarif and check.json
pcara check path/to/repo --allow-partial --force

# Ask the graph a question, or see what a change can affect
pcara query pcara-out --expression "nodes kind=route" --json
pcara impact pcara-out --changed backend/app.py --depth 2 --json

# Export for other tools, or compare two scans
pcara graph pcara-out --format dot
pcara export pcara-out --format markdown
pcara compare old/snapshot.json pcara-out/snapshot.json
```

To try it without a project of your own, scan a fixture from the checkout:

```sh
pcara check fixtures/rust-crypto --output target/demo --allow-partial
```

Run `pcara --help` or `pcara <command> --help` for every option.

### Output files

| File | Contents |
|---|---|
| `snapshot.json` | Files, symbols, imports, references, packages, cross-language links, capability tiers and diagnostics |
| `graph.json` | The same facts as a typed graph, with evidence and resolution state on every edge |
| `findings.json` | Rule findings in the normalized `finding` format |
| `findings.sarif` | The same findings as SARIF 2.1.0 |
| `check.json` | Rules that ran, files checked and skipped, and what the rules do not cover |

An empty findings list does not mean the code is secure. Read `check.json` for
what was and was not checked.

### Exit codes

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | Execution error |
| `2` | Invalid arguments or output state |
| `3` | A policy threshold failed, such as `pcara check --fail-on high` |
| `4` | Some files were only partly analyzed; `--allow-partial` turns this into `0` |

### Incremental scans

`pcara scan --workspace .` also stores the results in a local SQLite workspace
under `.pcara/` and reuses parsed files on later scans. `pcara workspace
inspect|verify|backup|export` manages it, and `--no-cache` forces a full parse.

## CryptoSec audits

CryptoSec imports recorded analyzer output and turns it into an audit that can
be reviewed, gated in CI and shared as a signed bundle:

```sh
pcara check path/to/repo --output check-out --allow-partial
pcara cryptosec audit path/to/repo --sarif check-out/findings.sarif --output cryptosec-out
pcara cryptosec report cryptosec-out --format html --output report.html
pcara cryptosec gate cryptosec-out --fail-on-severity critical
```

Bundles can carry a hybrid Ed25519 + ML-DSA-65 signature, and every audit
includes a CycloneDX inventory of the cryptography in use. An AI review and a
sandboxed worker for running a project's own tests are both off unless you ask
for them. See the [reference](docs/CRYPTOSEC.md), the
[workflow guide](docs/CRYPTOSEC-WORKFLOW.md) and the
[benchmark](docs/CRYPTOSEC-BENCHMARK.md), which measures the rules against
published advisories.

## Limits

- The engine reads syntax. It has no call graph, data flow or type inference;
  a few rules follow names within a Rust workspace.
- JavaScript, Go, C# and C files are read only for cross-language links, not
  parsed for symbols.
- Solana, CosmWasm and ink! projects are recognized and audited as Rust. No
  rules are specific to them yet.
- `pcara impact` can only follow links it found. It warns about gaps it can see,
  but a short list does not prove that nothing else depends on a file.
- TypeScript path aliases are read from `tsconfig.json` or `jsconfig.json`, not
  from bundler settings or npm packages. Python search paths set at run time are
  not followed.
- Frameworks and dynamic patterns the extractors do not know are left out
  rather than guessed. [`docs/G2-CORPUS.md`](docs/G2-CORPUS.md) lists accuracy
  and known gaps.

## Documentation

| Topic | Document |
|---|---|
| Building, testing and releasing | [development.md](docs/development.md) |
| Cross-language links: patterns, accuracy, limits | [G2-CORPUS.md](docs/G2-CORPUS.md) |
| Published schemas and the extension protocol | [CONTRACTS.md](docs/CONTRACTS.md) |
| Migrating from schema 0.1.0 | [SNAPSHOT-0.2-MIGRATION.md](docs/SNAPSHOT-0.2-MIGRATION.md) |
| SARIF import and export | [SARIF.md](docs/SARIF.md) |
| Findings per commit (experimental) | [TIMELINE.md](docs/TIMELINE.md) |
| CryptoSec reference and workflow | [CRYPTOSEC.md](docs/CRYPTOSEC.md), [CRYPTOSEC-WORKFLOW.md](docs/CRYPTOSEC-WORKFLOW.md) |
| CryptoSec detection benchmark | [CRYPTOSEC-BENCHMARK.md](docs/CRYPTOSEC-BENCHMARK.md) |
| PolyForge | [POLYFORGE.md](docs/POLYFORGE.md) |
| MCP server and dashboard | [MCP.md](docs/MCP.md), [UI.md](docs/UI.md) |
| AI providers and what leaves your machine | [AI-PROVIDERS.md](docs/AI-PROVIDERS.md) |
| Performance, coverage and fuzzing | [BENCHMARK.md](docs/BENCHMARK.md) |
| Verifying and signing releases | [RELEASE-SIGNING.md](docs/RELEASE-SIGNING.md) |
| Design decisions | [Architecture decision records](docs/adr/README.md) |
| Legacy v1 application | [LEGACY-V1.md](docs/LEGACY-V1.md), [V1-PYTHON-ANALYZER.md](docs/V1-PYTHON-ANALYZER.md) |

The repository also keeps the earlier Python and React application under
`services/` and `frontend/`. It is not the supported product and starts only
with the `legacy` Compose profile (`docker compose -f docker-compose.dev.yml
--profile legacy up`).

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request. Report
vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## License

Apache License 2.0. See [LICENSE](LICENSE), [NOTICE](NOTICE) and
[THIRD_PARTY.md](THIRD_PARTY.md). Notable changes are in
[CHANGELOG.md](CHANGELOG.md).
