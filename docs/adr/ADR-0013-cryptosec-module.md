# ADR-0013: CryptoSec as a separate module

**Status:** Accepted, 2026-12-15. Amended by
[ADR-0025](ADR-0025-cryptosec-rust-project-audits.md), which adds Rust projects.

## Context

Audit features are specific to crypto projects and change faster than the
engine. The engine should stay general, and the audit module should be able to
ship separately.

## Decision

1. Audit logic lives in the optional crate `pcara-cryptosec`. Core crates never
   depend on it.
2. It reuses the published contracts. Findings use the normal `finding` format,
   and only the audit manifest is new.
3. It imports recorded analyzer output as SARIF or Slither JSON. It does not
   execute repository code or bundle an analyzer. Slither is AGPL-licensed, so
   only its output is read.
4. Findings stay candidates unless the source gave another valid status. The
   manifest says whether analysis was not run, imported or partial, and an empty
   result is never reported as a clean audit.

## Consequences

The module can move to its own repository without changing PCARA's contracts.
Anything that executes code needs its own policy, which
[ADR-0027](ADR-0027-cryptosec-sandboxed-worker-policy.md) provides.
