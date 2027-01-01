# ADR-0014: Signed report bundles

**Status:** Accepted, 2026-12-15. Extended by
[ADR-0023](ADR-0023-cryptosec-hybrid-post-quantum-signing.md), which adds
post-quantum signatures.

## Context

An audit has to be handed over or archived as one file whose content and signer
can be checked offline, years later.

## Decision

1. A bundle is a deterministic `.tar.gz` with the audit files, the HTML report
   and a manifest, `bundle.json`. Names, order, modes and times are fixed, so
   the same audit and key give identical bytes.
2. `bundle_id` is a hash over the schema version, producer, audit and snapshot
   IDs, and the ordered list of files with their digests and sizes. It does not
   cover the signature.
3. Signing is optional. An Ed25519 signature covers
   `cryptosec-bundle-v1\n{bundle_id}`. A signature that is present is always
   checked.
4. Without a trusted key, a valid signature proves only that the bundle is
   consistent, and verification warns that the signer is unknown.
5. Verification reads at most 64 MiB compressed, 256 MiB uncompressed and 128
   MiB per file. It rejects unexpected, duplicate or unsafe entries and never
   extracts files to disk.

## Consequences

Bundles can be verified without a server. A signature authenticates bytes and a
key. It does not validate the findings.
