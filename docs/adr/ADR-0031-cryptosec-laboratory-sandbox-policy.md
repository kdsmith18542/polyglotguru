# ADR-0031: Limits for fuzzing and laboratory work

**Status:** Accepted, 2026-12-24

## Context

Fuzzing, symbolic execution, chain simulation and exploit reproduction can add
evidence to an audit, but each one runs code or needs outside state.

## Decision

1. The worker of [ADR-0027](ADR-0027-cryptosec-sandboxed-worker-policy.md) is
   the only place where such work may run. Its controls apply unchanged.
2. Forge and Cargo tests are allowed. Fuzzing is allowed through a dedicated
   profile once its image has a software inventory, a license review and a
   passing conformance run.
3. Symbolic execution is not included. Chain simulation and exploit
   reproduction are excluded because they need a network or chain state.
   Results from an external setup can still be imported.
4. Inputs come from this repository's fixtures, or from the pinned benchmark
   projects when they are already on the machine.
5. A profile may not exceed these limits:

| Limit | Maximum |
|---|---:|
| CPUs | 4 |
| Memory | 4,096 MB |
| Processes | 512 |
| Scratch space | 4,096 MB |
| Standard output and error | 4 MiB each |
| Time per command | 900 seconds |
| Default fuzzing run | 60 seconds |

## Consequences

Laboratory results never change an audit's findings or ID. No fuzzing image has
been published yet.
