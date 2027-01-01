# ADR-0030: Release signing

**Status:** Accepted, 2026-12-24

## Context

A checksum file shows that an archive is intact, not who published it. Anyone
who can replace the release files can replace the checksums too.

## Decision

1. Each release has one signature, over `SHA256SUMS`, which covers every
   archive.
2. The algorithm is the hybrid of
   [ADR-0023](ADR-0023-cryptosec-hybrid-post-quantum-signing.md). Ed25519-only
   release signatures are not accepted.
3. The payload is
   `pcara-release-v1-hybrid\n{tag}\n{file name}\n{sha256 of file}\n{ed25519 public hex}\n{ml-dsa-65 public hex}`,
   with the ML-DSA context string `pcara-release-v1`. A bundle signature cannot
   be passed off as a release signature, and a signature cannot be moved to
   another tag.
4. The signature is a JSON file, `SHA256SUMS.sig.json`, with its own schema.
5. `pcara release verify` requires a trusted key. Revocation wins over trust,
   and each archive named is checked against `SHA256SUMS`.
6. Public keys are published in `release-keys/trusted.txt` and revoked ones in
   `release-keys/revoked.txt`.
7. Releases are signed offline by the maintainer. The private key never reaches
   CI or GitHub. Signing in CI was rejected because anyone who compromised a
   workflow could sign.

## Consequences

Every release needs a manual step, and no workflow stops an unsigned draft from
being published. A first-time user needs a `pcara` they already trust, such as
one built from source. [RELEASE-SIGNING.md](../RELEASE-SIGNING.md) has the
procedure.
