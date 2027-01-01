# ADR-0023: Hybrid post-quantum bundle signatures

**Status:** Accepted, 2026-12-22. Extends
[ADR-0014](ADR-0014-cryptosec-signed-bundles.md).

## Context

Report bundles are kept for years. A large quantum computer could forge
Ed25519, which would make old signatures worthless. ML-DSA-65 is newer and could
have its own flaws. Requiring both protects against either failure, as long as
an attacker cannot present an Ed25519-only bundle where a hybrid one is
expected.

## Decision

1. The algorithm `ed25519+ml-dsa-65` signs one payload with both, and a
   verifier accepts it only when both verify. Ed25519 alone stays available.
2. The payload is
   `cryptosec-bundle-v2-hybrid\n{bundle_id}\n{ed25519_public_hex}\n{ml_dsa_65_public_hex}`,
   with the ML-DSA context string `cryptosec-bundle-v2`. Both public keys are
   bound in, so halves cannot be mixed.
3. ML-DSA-65 uses the deterministic variant of FIPS 204, so bundles stay
   reproducible.
4. The implementation is `fips204` with only `ml-dsa-65` enabled.
5. Private key files hold both 32-byte seeds
   (`ed25519+ml-dsa-65:<seed>:<seed>`). `keygen` creates hybrid keys by default.
6. A hybrid key has its own key ID, different from that of its Ed25519 half.
7. Trust is per algorithm. A trusted hybrid key accepts only hybrid signatures
   from that exact pair. `--require-post-quantum` rejects everything else.
8. Revoking an Ed25519 key also revokes hybrid keys that contain it.
9. Bundles use schema `1.1.0`. Bundles written as `1.0.0` still verify.

## Consequences

A signature adds about 10.5 KB before compression. Versions of `pcara` that
know only schema `1.0.0` reject new bundles instead of ignoring the
post-quantum half. `fips204` has not had a third-party audit.
