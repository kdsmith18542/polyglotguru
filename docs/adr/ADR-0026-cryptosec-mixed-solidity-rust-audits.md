# ADR-0026: Audits of mixed projects

**Status:** Accepted, 2026-12-22. Amends
[ADR-0025](ADR-0025-cryptosec-rust-project-audits.md).

## Context

A bridge and its relayer, or a rollup's contracts and node, often share one
repository. Auditing only the Solidity part left the Rust files out of the
audit's scope and coverage.

## Decision

1. A repository with Solidity stays an `evm` audit. When it also has Rust, the
   audit adds everything that a Rust audit records.
2. These audits use schema `1.2.0`, which requires the Rust fields and at least
   one file of each language. Other audits keep their versions.
3. A partial parse in either language marks the audit partial.
4. Reports show both languages.

## Consequences

One repository gets one audit, report and bundle. A large Rust project with a
few Solidity test files is also audited as `evm` with its Rust part.
