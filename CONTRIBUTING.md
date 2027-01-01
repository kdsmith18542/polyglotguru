# Contributing to PCARA

Thanks for helping. Open an issue first for anything larger than a small fix,
so the approach can be agreed before you write it.

## Ground rules

- **Analysis is passive.** Scan, check and audit paths must never execute
  repository code, build scripts, package hooks or tests. The only execution
  path is the opt-in gVisor worker
  ([ADR-0027](docs/adr/ADR-0027-cryptosec-sandboxed-worker-policy.md)).
- **Keep the core general.** CryptoSec and PolyForge are optional modules; the
  core crates must not depend on them.
- **Keep evidence.** Every graph edge, cross-language link and finding records
  where it came from and how certain it is.

## Build and test

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

CI also scans and validates the fixtures, checks the published schemas for
drift, enforces coverage floors and audits dependencies. The full list and the
local equivalents are in [docs/development.md](docs/development.md).

Do not commit generated output, `target/`, `data/repos/`, `.env`, `.pcara/` or
`pcara-out/`.

## Changing schemas or output

- A snapshot, graph or contract schema change needs a decision record in
  `docs/adr/` or a migration note, plus updated fixtures.
- Update golden files only after reviewing the difference:
  `UPDATE_GOLDEN=1 cargo test -p pcara-cli --test golden`.
- When dependencies change, run `python3 scripts/generate_sbom.py` to refresh
  `THIRD_PARTY.md` and `sbom.cdx.json`.

## Pull requests

- Add or update tests for the behavior you change.
- Add a line to `CHANGELOG.md` for anything a user would notice.
- Say which checks you ran and which you could not.

The legacy v1 application (`services/`, `frontend/`) takes only security and
migration fixes. Report vulnerabilities through [SECURITY.md](SECURITY.md), not
in an issue.
