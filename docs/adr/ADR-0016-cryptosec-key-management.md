# ADR-0016: Key IDs and trusted keys

**Status:** Accepted, 2026-12-15

## Context

Teams need to name keys in logs, trust more than one signer and avoid using a
private key that other users can read.

## Decision

1. A key ID is `key:sha256:...`, derived from the public key. It is printed by
   `keygen`, `inspect-key` and `verify-bundle` and is not stored in bundles.
2. `--trusted-keys` reads a text file with one public key per line. Blank lines
   and `#` comments are ignored, and at least one key is required.
3. With a trusted key set, unsigned bundles and unknown signers fail.
4. On Unix, a private key file that other users can read is refused. `keygen`
   creates files with mode `0600`.

## Consequences

Key IDs and lists are local tools, not certificates. Distributing trusted keys
is up to the operator.
