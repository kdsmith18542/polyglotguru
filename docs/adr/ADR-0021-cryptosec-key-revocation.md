# ADR-0021: Offline key revocation

**Status:** Accepted, 2026-12-18

## Context

When a signing key is replaced or exposed, verifiers must be able to reject it
even if it is still in a shared list of trusted keys.

## Decision

1. `--revoked-keys` reads a text file, up to 64 KiB, with one public key or key
   ID per line. At least one entry is required and duplicates are errors.
2. Revocation wins over trust. A bundle signed by a revoked key fails even when
   that key is also trusted.
3. `inspect-key --revoked-keys` reports whether a key is revoked.

## Consequences

Keys can be rotated with an overlap: trust both, then revoke the old one. The
list is a local file, with no online service, revocation dates or certificate
authority.
