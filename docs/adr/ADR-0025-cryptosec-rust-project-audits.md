# ADR-0025: Audits of Rust projects

**Status:** Accepted, 2026-12-22. Amends
[ADR-0013](ADR-0013-cryptosec-module.md). Amended by
[ADR-0026](ADR-0026-cryptosec-mixed-solidity-rust-audits.md), which covers
projects with both languages.

## Context

The rules already find problems in Rust node and wallet code, but CryptoSec
accepted only repositories with Solidity. Those findings could not be triaged,
reported or signed.

## Decision

1. A repository with Rust and no Solidity is audited as a Rust project.
2. The audit records the pinned toolchain and the Cargo packages. It never runs
   `cargo`, build scripts, macros or tests.
3. Findings come from imported SARIF, normally from `pcara check`.
4. The audit schema moves to `1.1.0` with optional Rust fields, required for
   Rust audits. Solidity-only audits keep writing `1.0.0`.
5. Triage, reports, gates, comparison and bundles work the same way.

## Consequences

Readers of `1.0.0` are unaffected by Solidity audits and need `1.1.0` for Rust.
Python, Go and TypeScript projects are still refused.
