# Changelog

Notable changes to the PCARA engine and the legacy v1 application. Schema
versions follow [ADR-0006](docs/adr/ADR-0006-output-schemas.md).

## [Unreleased]

### Fixed

- The Windows line in `SHA256SUMS` and in the archive's `.sha256` file no longer
  ends with a carriage return, which could break scripts that read them.

## [0.1.1] - 2027-01-02

More complete `pcara impact` results: more cross-language links and imports are
found, and likely gaps are reported.

### Added

- `pcara impact` warns when dependents may be missing: the changed file's
  language is not parsed, an import with a matching name could not be resolved,
  or its language has no links to the repository's other languages. The JSON
  output lists the same under `warnings`.
- HTTP links to servers written in Rust (axum, actix-web, Rocket) and Go
  (`net/http`, gorilla/mux, chi, gin, echo, fiber).
- Links between Tauri commands in Rust and the `invoke` calls that use them,
  reported with the kind `other`.
- TypeScript and JavaScript requests made through a helper that wraps `fetch`,
  written over several lines, or with a base address such as `${API_BASE}`.

### Changed

- Python imports that only resolve if a file inside a package is run as a script
  are marked `heuristic`, with low confidence.

### Fixed

- TypeScript imports through `paths` or `baseUrl` in `tsconfig.json` or
  `jsconfig.json`, such as `@/components/Button`, resolve to their files.
- Absolute Python imports resolve when the package is in a subfolder, such as
  `sdk/python`.

## [0.1.0] - 2027-01-01

The first release. Entries under Changed and Fixed compare it with earlier builds
from source.

### Added

**Engine**

- Python and TypeScript/TSX parsing with snapshot and graph exports, and
  `pcara scan`, `languages`, `validate` and `doctor`.
- Rust and Solidity parsing, with imports resolved across files and Cargo
  workspace crates. Cargo packages and their dependencies are part of the
  snapshot.
- Import bindings and cross-file references for Python and TypeScript.
- Cross-language links for HTTP/OpenAPI (JSON and YAML), gRPC (Python, Go, C#
  and JavaScript/TypeScript servers), C FFI, message queues, shared
  configuration and generated code, each confirmed or candidate.
- `pcara query`, `impact`, `compare`, `graph` and `export`, with JSONL, DOT,
  GraphML and Markdown output.
- A local SQLite workspace with incremental parsing: `pcara scan --workspace`
  and `pcara workspace`.
- `pcara schemas` to write the published schemas, and `pcara validate` for
  export pairs.
- `pcara extension` to validate and run external analyzers.
- SARIF 2.1.0 import and export, and `pcara analyze-v1`, a port of the v1 Python
  analyzer.

**Rules**

- `pcara check`, with findings as JSON and SARIF, a coverage report and
  `--fail-on`.
- `pcara timeline` (experimental), which charts the findings each Git commit
  added, cleared or carried, and how many items of a Markdown checklist were done.
- Rust rules for unsafe code, secrets in debug output, unchecked amount
  arithmetic, panics on untrusted input, nondeterminism in consensus code,
  unbounded queues (`RUST-UNBOUNDED-001`) and signed data stored before
  verification (`RUST-UNVERIFIED-001`).
- Solidity rules for malleable signatures, unchecked calldata suffixes, parallel
  arrays, unbounded fees and rates, division before multiplication and
  `msg.value` in loops.
- Solidity rules for unread proof elements (`SOL-PROOF-001`), proxy admin
  functions that shadow the implementation (`SOL-PROXY-001`) and records owned by
  whoever writes them first (`SOL-FRONTRUN-001`).
- Rust rules for verification jobs without a limit (`RUST-JOBS-001`), peer loops
  that never yield (`RUST-STARVE-001`) and chain state copied whole
  (`RUST-COPY-001`).
- A post-quantum cryptography inventory (`PQC-INV-001`) with an exposure tier
  for each use.
- The Rust rules skip test helpers, metrics, constants, checked amount types,
  full-range slices, indexes behind a length check or taken from a search of the
  same value, `serde_json` lookups, redacted key types and the node's own
  database, so they raise fewer false alarms.

**CryptoSec**

- `pcara cryptosec audit` for EVM, Rust and mixed projects, with SARIF and
  Slither import, threat models and attached evidence.
- Triage, a local review page, HTML and Markdown reports, a policy gate, audit
  comparison and decision export.
- Signed report bundles with hybrid Ed25519 + ML-DSA-65 keys, trusted and
  revoked key lists.
- A CycloneDX 1.7 cryptography inventory, `cbom.json`, in every audit.
- Dependency metadata and Forge or Cargo test results as audit evidence.
- An opt-in worker that runs allow-listed commands in gVisor on Linux, with or
  without root.
- An opt-in AI review whose claims must quote the source. Providers: OpenCode
  Go, OpenRouter, OpenAI, Anthropic, Meta, Xiaomi MiMo, Gemini, local servers
  and recorded answers.
- Labels for Anchor and Solana, CosmWasm and ink! projects.
- A benchmark of five pinned projects with published advisories, and a second,
  held-out corpus of twelve projects that no rule was written against.

**Tools**

- `pcara mcp`, a local MCP server for AI coding tools.
- `pcara ui`, a local dashboard with settings for provider API keys.
- `pcara polyforge`, a workspace and task planner with affected-package
  analysis, caching, license reports, SBOM, policy checks and plugins.
- `pcara release sign` and `pcara release verify`. No release key has been
  published yet.
- Builds for Linux, macOS and Windows, checked on each platform in CI.

### Changed

- Snapshot and graph schema is now `0.2.0`. See the
  [migration guide](https://github.com/kdsmith18542/polyglotguru/blob/main/docs/SNAPSHOT-0.2-MIGRATION.md).
- `cryptosec-audit` is now `1.2.0`, `cryptosec-bundle` `1.1.0` and
  `cryptosec-test-results` `1.1.0`. Documents in earlier versions stay valid,
  but earlier builds of `pcara` reject new bundles.
- `pcara cryptosec keygen` creates hybrid keys by default.
- Findings from `pcara check` keep their impact, remediation and rule facts when
  imported into an audit through SARIF.
- The release workflow is started by hand and publishes only archives that CI
  built and checked. Pushing a tag does not publish a release.
- Documentation is rewritten and reorganized.

### Fixed

- `pcara check` and `pcara scan` no longer stop on file names with stray dots,
  such as `service.test..ts`, or on TypeScript imports with an empty path.
- Deeply nested source no longer overflows the stack on Windows.
- The review page and dashboard accept connections reliably on macOS.
- `SOL-ARRAYS-001` recognises a length check that is part of a longer condition,
  such as `a.length == 0 || a.length != b.length`.
- HTTPS works for hosted AI providers and the PolyForge remote cache. Every
  `https://` request used to fail because no TLS library was connected.

### Security

- `serde_json` and `rusqlite` updated to clear published advisories.
- GitHub Actions are pinned to commits and container images to digests.
- A crafted repository can no longer hang a scan with many wildcards in a Cargo
  workspace pattern or a `Forge.toml` glob.

### Legacy v1

- The v1 application starts only with the `legacy` Compose profile, no longer
  mounts the Docker socket, and requires a strong `JWT_SECRET`.
- Analyzers no longer run build tools from cloned repositories.
- Clones are limited to HTTPS addresses on an allow list, with size and time
  limits.
- Containers run without root, and Redis requires a password.
- Jobs are split by language, with retries and recovery, and the database uses
  migrations.
- The AI question endpoint is disabled.
- The frontend no longer shows sample data, and reports unknown values as
  unknown.
