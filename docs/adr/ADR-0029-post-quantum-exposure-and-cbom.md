# ADR-0029: Quantum exposure and cryptography inventory

**Status:** Accepted, 2026-12-24

## Context

The post-quantum inventory listed every use with the same weight, which gives
no help in deciding where to start. Other tools also need the inventory in a
standard format.

## Decision

### 1. Exposure tiers

Each `PQC-INV-001` finding has an `exposure`, an `exposure_rank`, the
`exposure_basis` that decided it and `exposure_method: heuristic`.

| Rank | Exposure | Meaning |
|---:|---|---|
| 1 | `consensus-or-validator` | Consensus, validator, voting or staking keys |
| 2 | `transaction-or-wallet` | Wallets and transaction or message signing |
| 3 | `long-lived-published` | Node identity, certificates and release keys |
| 4 | `p2p-handshake` | Peer-to-peer and transport handshakes |
| 5 | `session` | Short-lived keys |
| 6 | `unclassified` | No signal |
| 7 | `dev-or-build-only` | Development or build dependencies |

The signals are, in order, the functions that use the import and their callers,
the file path and the package name. The most exposed tier wins. Tests are
ignored. Severity stays informational, so gates do not change.

### 2. CycloneDX inventory

Every audit writes `cbom.json` in CycloneDX 1.7: one component per algorithm,
its uses with their exposure, and the libraries that provide it. It has no
timestamp, and its serial number comes from the audit ID. The manifest, bundles
and signatures cover it. Audits without the file stay valid.

### 3. What it does not claim

The tier is read from names, paths and calls. The inventory covers algorithms
in the code, not keys, certificates or protocols in a running system.

## Consequences

Teams get an order of work. Raising severity by exposure was rejected because
gates would fail on an inventory.
