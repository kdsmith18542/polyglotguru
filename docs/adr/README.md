# Architecture decision records

Each record states one decision that shapes PCARA, why it was made and what
follows from it. Later records can amend earlier ones. The product guides in
[`docs/`](../) describe current behavior; these records explain the reasons.

| Record | Decision | Status |
|---|---|---|
| [ADR-0001](ADR-0001-workspace-layout.md) | Workspace layout | Accepted |
| [ADR-0002](ADR-0002-cli-contract.md) | Command-line contract | Accepted |
| [ADR-0003](ADR-0003-tree-sitter-strategy.md) | Tree-sitter parsing and capability tiers | Accepted, amended by ADR-0011 |
| [ADR-0004](ADR-0004-v1-api-retention.md) | Keeping the v1 API and frontend | Accepted |
| [ADR-0005](ADR-0005-local-storage.md) | Local workspace storage | Accepted |
| [ADR-0006](ADR-0006-output-schemas.md) | Output schemas and versioning | Accepted |
| [ADR-0007](ADR-0007-bridge-identity.md) | Cross-language link model | Accepted |
| [ADR-0011](ADR-0011-cryptosec-language-order.md) | Rust and Solidity parsing | Accepted |
| [ADR-0012](ADR-0012-cargo-packages-in-snapshot.md) | Cargo packages in the snapshot | Accepted |
| [ADR-0013](ADR-0013-cryptosec-module.md) | CryptoSec as a separate module | Accepted, amended by ADR-0025 |
| [ADR-0014](ADR-0014-cryptosec-signed-bundles.md) | Signed report bundles | Accepted, extended by ADR-0023 |
| [ADR-0015](ADR-0015-cryptosec-local-review-server.md) | Local review server | Accepted |
| [ADR-0016](ADR-0016-cryptosec-key-management.md) | Key IDs and trusted keys | Accepted |
| [ADR-0017](ADR-0017-cryptosec-gate-and-retest.md) | Policy gate and audit comparison | Accepted |
| [ADR-0018](ADR-0018-rust-and-solidity-import-bindings.md) | Rust and Solidity import resolution | Accepted |
| [ADR-0019](ADR-0019-findings-and-first-rules.md) | Findings, `pcara check` and the first rules | Accepted |
| [ADR-0020](ADR-0020-cryptosec-audit-sidecars.md) | Evidence attached to audits | Accepted |
| [ADR-0021](ADR-0021-cryptosec-key-revocation.md) | Offline key revocation | Accepted |
| [ADR-0022](ADR-0022-cryptosec-tier-c-worker-gate.md) | Requirements before running project code | Accepted, met by ADR-0027 |
| [ADR-0023](ADR-0023-cryptosec-hybrid-post-quantum-signing.md) | Hybrid post-quantum bundle signatures | Accepted |
| [ADR-0024](ADR-0024-crate-data-flow-for-rules.md) | Data flow for Rust rules | Accepted |
| [ADR-0025](ADR-0025-cryptosec-rust-project-audits.md) | Audits of Rust projects | Accepted, amended by ADR-0026 |
| [ADR-0026](ADR-0026-cryptosec-mixed-solidity-rust-audits.md) | Audits of mixed projects | Accepted |
| [ADR-0027](ADR-0027-cryptosec-sandboxed-worker-policy.md) | Sandboxed worker policy | Accepted |
| [ADR-0028](ADR-0028-cryptosec-ai-review-layer.md) | AI review | Accepted |
| [ADR-0029](ADR-0029-post-quantum-exposure-and-cbom.md) | Quantum exposure and cryptography inventory | Accepted |
| [ADR-0030](ADR-0030-post-quantum-release-signing.md) | Release signing | Accepted |
| [ADR-0031](ADR-0031-cryptosec-laboratory-sandbox-policy.md) | Limits for fuzzing and laboratory work | Accepted |

Numbers missing from the list are not in use.
